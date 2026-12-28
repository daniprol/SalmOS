use std::io;
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex};

use os_core::{Actor, Message};
use serde_json::json;

use super::*;

/// Keeps every write apart, to prove that a question is one write.
#[derive(Clone, Default)]
struct Writes(Arc<Mutex<Vec<String>>>);

impl Write for Writes {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0.lock().unwrap().push(String::from_utf8(bytes.to_vec()).unwrap());
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        self.0.lock().unwrap().push("flush".into());
        Ok(())
    }
}

fn brain() -> (StdioBrain, Writes, Sender<String>) {
    let writes = Writes::default();
    let (answers, receiver) = channel();
    (StdioBrain::new(Box::new(writes.clone()), receiver), writes, answers)
}

fn event() -> EventRecord {
    let message = Message::new(Actor::Human, "notes", "type", json!({ "text": "a\nb" }));
    EventRecord { seq: 1, at_ms: 5, message }
}

fn request() -> AgentRequest {
    serde_json::from_value(json!({
        "task_id": "t1", "window_id": "notes", "prompt": "Help", "state": {}, "ui_tree": {},
        "messages": ["type"]
    }))
    .unwrap()
}

/// Sends an answer that is no use and then a good one. Returns what the model hears in between.
fn correction_of(answer: impl ToString) -> String {
    let (mut brain, writes, answers) = brain();
    answers.send(answer.to_string()).unwrap();
    answers.send(json!({ "id": 1, "tools": [] }).to_string()).unwrap();
    assert_eq!(brain.reason(&request(), &mut |_| {}), Ok(vec![]));
    let correction: Value = serde_json::from_str(&writes.0.lock().unwrap()[2]).unwrap();
    assert_eq!(correction["id"], 1);
    correction["error"].as_str().unwrap().into()
}

#[test]
fn a_question_is_one_flushed_line_and_the_ids_count_up() {
    let (mut brain, writes, answers) = brain();
    let hint = json!({
        "id": 1, "decision": "SHOW_GHOST_HINT", "label": "Summarize", "msg_type": "sum"
    });
    answers.send(hint.to_string()).unwrap();
    answers.send(json!({ "id": 2, "tools": [{ "tool": "inspect_ui" }] }).to_string()).unwrap();

    let decision = brain.classify_event(&event(), &json!({ "count": 1 }));
    assert_eq!(
        decision,
        Ok(BouncerDecision::ShowGhostHint {
            label: "Summarize".into(),
            msg_type: "sum".into(),
            payload: json!({})
        })
    );
    let calls = brain.reason(&request(), &mut |_| {}).unwrap();
    assert_eq!(calls, [ToolCall::InspectUi { window_id: None, code_lines: None }]);

    let writes = writes.0.lock().unwrap();
    let [bouncer, flush, architect, _] = writes.as_slice() else { panic!("{writes:?}") };
    assert_eq!(flush, "flush");
    assert!(bouncer.starts_with(r#"{"id":1,"tier":"bouncer","event":{"#), "{bouncer}");
    assert_eq!(bouncer.matches('\n').count(), 1);
    assert!(architect.starts_with(r#"{"id":2,"tier":"architect","request":{"#), "{architect}");
}

#[test]
fn late_answers_are_skipped() {
    let (mut brain, _, answers) = brain();
    brain.bouncer_timeout = Duration::ZERO;
    let error = brain.classify_event(&event(), &json!({})).unwrap_err().to_string();
    assert!(error.contains("no answer to question 1"), "{error}");

    answers.send(json!({ "id": 1, "decision": "IGNORE" }).to_string()).unwrap();
    answers.send(json!({ "id": 2, "tools": [] }).to_string()).unwrap();
    assert_eq!(brain.reason(&request(), &mut |_| {}), Ok(vec![]));
}

#[test]
fn after_a_malformed_answer_the_model_can_try_again() {
    let text = correction_of(json!({
        "id": 1, "tools": [{ "tool": "inspect_ui" }, { "tool": "open_door" }]
    }));
    assert!(text.contains("tool call 2: unknown variant `open_door`"), "{text}");
    assert!(text.contains("`patch_window`"), "{text}");

    assert!(correction_of(json!({ "id": 1, "tool": "inspect_ui" })).contains("needs `tools`"));
    assert!(correction_of(json!({ "tools": [] })).contains("the `id` must be 1"));
    assert!(correction_of(json!({ "id": 7, "tools": [] })).contains("the `id` must be 1"));
    assert!(correction_of("{ tools }").contains("not JSON"));
}

#[test]
fn the_model_can_give_up() {
    let (mut brain, _, answers) = brain();
    let answer = json!({ "id": 1, "error": "I can't see the window" });
    answers.send(answer.to_string()).unwrap();
    let error = OsError::Brain("I can't see the window".into());
    assert_eq!(brain.reason(&request(), &mut |_| {}), Err(error));
}

#[test]
fn silence_ends_the_task() {
    let (mut brain, _, answers) = brain();
    brain.architect_timeout = Duration::ZERO;
    let text = brain.reason(&request(), &mut |_| {}).unwrap_err().to_string();
    assert!(text.contains("no answer to question 1"), "{text}");

    drop(answers);
    let text = brain.reason(&request(), &mut |_| {}).unwrap_err().to_string();
    assert!(text.contains("the input closed"), "{text}");
}

#[test]
fn a_bad_bouncer_answer_is_corrected_like_any_other() {
    let (mut brain, writes, answers) = brain();
    let hint = |prompt: &str| {
        json!({
            "id": 1, "decision": "SHOW_GHOST_HINT", "label": "Sum", "msg_type": "os.ask",
            "prompt": prompt
        })
    };
    answers.send(hint("").to_string()).unwrap();
    answers.send(hint("Sum it up").to_string()).unwrap();
    assert!(matches!(
        brain.classify_event(&event(), &json!({})),
        Ok(BouncerDecision::ShowGhostHint { payload, .. }) if payload["prompt"] == "Sum it up"
    ));
    let correction = writes.0.lock().unwrap()[2].clone();
    assert!(correction.contains("it needs `prompt`"), "{correction}");

    drop(answers);
    let error = brain.classify_event(&event(), &json!({})).unwrap_err().to_string();
    assert!(error.contains("the input closed"), "{error}");
}

#[test]
fn an_answer_can_have_many_lines() {
    for line in [r#" {"id":1,"tools":[]} "#, r#"{"tools":[]}"#, "{"] {
        assert!(is_answer(line), "{line}");
    }
    for line in ["click ok", "42", "[1]", ""] {
        assert!(!is_answer(line), "{line}");
    }
    for (text, unfinished) in [("{", true), ("{\"id\":1,\n", true), ("{}", false), ("{ x", false)] {
        assert_eq!(is_unfinished(text), unfinished, "{text}");
    }
}
