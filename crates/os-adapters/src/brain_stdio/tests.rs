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

fn reason_with(answer: Value) -> Result<Vec<ToolCall>, OsError> {
    let (mut brain, _, answers) = brain();
    answers.send(answer.to_string()).unwrap();
    brain.reason(&request())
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
        BouncerDecision::ShowGhostHint {
            label: "Summarize".into(),
            msg_type: "sum".into(),
            payload: Value::Null
        }
    );
    let calls = brain.reason(&request()).unwrap();
    assert_eq!(calls, [ToolCall::InspectUi { window_id: None }]);

    let writes = writes.0.lock().unwrap();
    let [bouncer, flush, architect, _] = writes.as_slice() else { panic!("{writes:?}") };
    assert_eq!(flush, "flush");
    assert!(bouncer.starts_with(r#"{"id":1,"tier":"bouncer","event":{"#), "{bouncer}");
    assert_eq!(bouncer.matches('\n').count(), 1);
    assert!(architect.starts_with(r#"{"id":2,"tier":"architect","request":{"#), "{architect}");
}

#[test]
fn late_and_unrelated_lines_are_skipped() {
    let (mut brain, _, answers) = brain();
    brain.bouncer_timeout = Duration::ZERO;
    assert_eq!(brain.classify_event(&event(), &json!({})), BouncerDecision::Ignore);

    answers.send(json!({ "id": 1, "decision": "IGNORE" }).to_string()).unwrap();
    answers.send("not json".into()).unwrap();
    answers.send(json!({ "id": 9, "tools": [{ "tool": "inspect_ui" }] }).to_string()).unwrap();
    answers.send(json!({ "id": 2, "tools": [] }).to_string()).unwrap();
    assert_eq!(brain.reason(&request()), Ok(vec![]));
}

#[test]
fn a_malformed_answer_says_what_is_wrong() {
    let error = reason_with(json!({
        "id": 1, "tools": [{ "tool": "inspect_ui" }, { "tool": "open_door" }]
    }));
    let text = error.unwrap_err().to_string();
    assert!(text.contains("tool call 2: unknown variant `open_door`"), "{text}");
    assert!(text.contains("`patch_window`"), "{text}");

    let text = reason_with(json!({ "id": 1, "tool": "inspect_ui" })).unwrap_err().to_string();
    assert!(text.contains("needs `tools`"), "{text}");
}

#[test]
fn the_model_can_give_up() {
    let answer = reason_with(json!({ "id": 1, "error": "I can't see the window" }));
    assert_eq!(answer, Err(OsError::Brain("I can't see the window".into())));
}

#[test]
fn silence_ends_the_task() {
    let (mut brain, _, answers) = brain();
    brain.architect_timeout = Duration::ZERO;
    let text = brain.reason(&request()).unwrap_err().to_string();
    assert!(text.contains("no answer to question 1"), "{text}");

    drop(answers);
    let text = brain.reason(&request()).unwrap_err().to_string();
    assert!(text.contains("the input closed"), "{text}");
}

#[test]
fn a_bad_bouncer_answer_means_ignore() {
    let (mut brain, _, answers) = brain();
    answers.send(json!({ "id": 1, "decision": "SHOW_GHOST_HINT" }).to_string()).unwrap();
    assert_eq!(brain.classify_event(&event(), &json!({})), BouncerDecision::Ignore);
}

#[test]
fn only_objects_with_an_id_are_answers() {
    assert!(is_answer(r#" {"id":1,"tools":[]} "#));
    for line in ["click ok", "42", "[1]", r#"{"tools":[]}"#, r#"{"id":1"#, ""] {
        assert!(!is_answer(line), "{line}");
    }
}
