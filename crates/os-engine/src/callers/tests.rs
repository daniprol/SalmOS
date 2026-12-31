//! An agent outside of SalmOS, from its first call to the end. The test plays the program and the person.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use os_core::{
    Actor, CallerNews, Door, HearCaller, Outcome, Run, Source, ToolCall,
    ToolResult, UiNode, WayIn,
};
use serde_json::{Value, json};

use super::turns::QUIET_MS;
use super::{MAX_CALLERS, OVER};
use crate::runtime::test_app::{LETTERS, TestDesk};

mod limits;

/// What the door gave to the program at the other end. `None` when the door is closed.
type Line = Arc<Mutex<Option<HearCaller>>>;
/// `None` as long as the caller waits.
type Answer = Arc<Mutex<Option<ToolResult>>>;

/// Closes the door of the test when it is dropped.
struct Close(Line);

impl Drop for Close {
    fn drop(&mut self) {
        *self.0.lock().unwrap() = None;
    }
}

fn door(line: &Line) -> Door {
    let line = line.clone();
    let way = WayIn { name: "Toy".into(), command: "toy add salmos".into() };
    Door {
        ways: vec![way],
        open: Arc::new(move |hear| {
            *line.lock().unwrap() = Some(hear);
            Ok(Box::new(Close(line.clone())))
        }),
    }
}

fn set(desk: &mut TestDesk, is_open: bool) {
    desk.person("desktop", "os.setting", json!({ "key": "outside", "value": is_open }));
}

/// A desk with the windows `one`, `pad` and the private `letters`, and an open door. `pad` is in front.
fn desk() -> (TestDesk, Line) {
    let mut desk = TestDesk::new();
    let line = Line::default();
    desk.os.callers.door = Some(door(&line));
    for app in ["one", LETTERS, "pad"] {
        desk.open(app);
    }
    set(&mut desk, true);
    (desk, line)
}

fn look(window_id: &str) -> ToolCall {
    let window_id = (!window_id.is_empty()).then_some(window_id);
    serde_json::from_value(json!({ "tool": "inspect_ui", "window_id": window_id })).unwrap()
}

fn send(window_id: &str, msg_type: &str, payload: Value) -> ToolCall {
    ToolCall::SendMessage { window_id: window_id.into(), msg_type: msg_type.into(), payload }
}

fn write(text: &str) -> ToolCall {
    send("pad", "body", json!({ "value": text }))
}

impl TestDesk {
    /// Program number `caller` calls. Its answer comes at once or later.
    fn call(&mut self, caller: u64, call: ToolCall) -> Answer {
        let answer = Answer::default();
        let given = answer.clone();
        self.os.hear_caller(CallerNews::Called {
            caller,
            name: format!("Toy {caller}"),
            call,
            answer: Box::new(move |result| *given.lock().unwrap() = Some(result)),
        });
        self.rest();
        answer
    }

    /// A call that has to be over now.
    #[track_caller]
    fn result_of(&mut self, caller: u64, call: ToolCall) -> ToolResult {
        self.call(caller, call).lock().unwrap().take().unwrap()
    }

    fn rest(&mut self) {
        assert!(self.os.run_until_idle(Duration::from_secs(20)));
    }

    fn answer(&mut self, answer: &str, payload: Value) {
        let mut payload = payload;
        payload["arg"] = json!(self.question().unwrap().0);
        self.person("desktop", answer, payload);
        self.rest();
    }

    /// The person gives `caller` the window `pad` only.
    fn let_in(&mut self, caller: u64) {
        self.call(caller, look("pad"));
        self.answer("os.permit", json!({}));
    }

    fn visits(&self) -> Vec<Run> {
        self.os.agent_status().runs
    }

    /// The ids of the connected callers, for `os.end_caller`.
    fn callers(&self) -> Vec<String> {
        self.os.outside().unwrap().callers.into_iter().map(|caller| caller.id).collect()
    }
}

fn is_waiting(answer: &Answer) -> bool {
    answer.lock().unwrap().is_none() && Arc::strong_count(answer) > 1
}

/// The program was told nothing, and nothing comes any more. For it that is a no.
fn is_dropped(answer: &Answer) -> bool {
    answer.lock().unwrap().is_none() && Arc::strong_count(answer) == 1
}

#[test]
fn the_first_call_asks_and_a_yes_gives_one_window() {
    let (mut desk, _line) = desk();
    let first = desk.call(1, look("pad"));
    assert!(is_waiting(&first));
    let question = desk.os.desktop().questions.remove(0);
    let UiNode::Permission { action, words, lasting, trust, .. } = question else { panic!() };
    assert_eq!(action, "“Toy 1” wants to use your windows");
    assert_eq!(words.unwrap().allow, "Only Pad");
    assert_eq!((lasting.as_str(), trust.as_str()), ("All windows", ""));

    desk.answer("os.permit", json!({}));
    let result = first.lock().unwrap().take().unwrap();
    assert!(result.ok && result.output.to_string().contains("clear"), "{result:?}");
    assert_eq!(desk.question(), None);

    let mine = desk.result_of(1, look("")).output;
    assert_eq!(mine["windows"].as_array().unwrap().len(), 1, "{mine}");
    assert_eq!(mine["windows"][0]["id"], "pad");
    assert!(mine.get("apps").is_none());
    assert!(desk.result_of(1, write("hello")).ok);
    assert_eq!(desk.model("pad")["body"], "hello");
}

#[test]
fn a_no_ends_it_until_the_program_connects_again() {
    let (mut desk, _line) = desk();
    let first = desk.call(1, write("hello"));
    desk.answer("os.deny", json!({}));
    assert!(is_dropped(&first));
    assert_eq!(desk.model("pad")["body"], "");
    assert_eq!(desk.result_of(1, look("pad")), ToolResult::error(OVER));
    assert_eq!(desk.question(), None, "it can't ask again and again");
    assert!(desk.visits().iter().all(|run| run.outcome != Outcome::Working), "nothing goes on");

    desk.os.hear_caller(CallerNews::Left { caller: 1 });
    desk.call(2, look("pad"));
    assert!(desk.question().is_some());
}

#[test]
fn a_visit_is_one_step_to_undo_and_the_next_call_begins_another() {
    let (mut desk, _line) = desk();
    desk.person("pad", "body", json!({ "value": "mine" }));
    desk.let_in(1);
    desk.result_of(1, write("a"));
    desk.result_of(1, write("b"));
    let done = ToolCall::Reply { text: "I wrote it.".into() };
    assert!(desk.result_of(1, done).ok);

    let run = desk.visits().pop().unwrap();
    assert_eq!((run.program.as_str(), run.window_id.as_str()), ("Toy 1", "pad"));
    assert_eq!(run.foreign, [Source::Program { name: "Toy 1".into() }]);
    assert!(matches!(run.outcome, Outcome::Done { .. }), "{:?}", run.outcome);
    desk.person("desktop", "os.undo_run", json!({ "arg": run.id }));
    assert_eq!(desk.model("pad")["body"], "mine");

    desk.person("pad", "body", json!({ "value": "mine again" }));
    assert!(desk.result_of(1, write("c")).ok, "it is still let in");
    assert_eq!(desk.question(), None);
    let run = desk.visits().pop().unwrap();
    assert_eq!(run.outcome, Outcome::Working);
    // The caller has not said that it is done, and that is no reason to send it away.
    desk.person("desktop", "os.undo_run", json!({ "arg": run.id }));
    assert_eq!(desk.model("pad")["body"], "mine again");
    assert!(desk.result_of(1, look("pad")).ok);
}

#[test]
fn a_quiet_visit_ends_by_itself() {
    let (mut desk, _line) = desk();
    desk.let_in(1);
    desk.result_of(1, write("a"));
    let is_open = |desk: &TestDesk| desk.visits().pop().unwrap().outcome == Outcome::Working;
    desk.now.set(desk.now.get() + QUIET_MS - 1);
    desk.rest();
    assert!(is_open(&desk));
    desk.now.set(desk.now.get() + 1);
    desk.rest();
    assert!(!is_open(&desk));
    assert!(desk.result_of(1, write("b")).ok);
}

#[test]
fn calls_at_the_same_time_wait_in_line() {
    let (mut desk, _line) = desk();
    let first = desk.call(1, write("a"));
    let second = desk.call(1, write("b"));
    assert!(is_waiting(&first) && is_waiting(&second));
    desk.answer("os.permit", json!({}));
    assert!(first.lock().unwrap().take().unwrap().ok && second.lock().unwrap().take().unwrap().ok);
    assert_eq!(desk.model("pad")["body"], "b");
}

#[test]
fn the_door_follows_the_setting() {
    let (mut desk, line) = desk();
    desk.let_in(1);
    desk.result_of(1, write("a"));
    // What was on its way comes after the door is closed.
    let late = line.lock().unwrap().clone().unwrap();
    set(&mut desk, false);
    assert!(line.lock().unwrap().is_none(), "the door is closed");
    assert!(desk.callers().is_empty());
    assert_eq!(desk.visits().pop().unwrap().outcome, Outcome::Stopped);
    late(CallerNews::Left { caller: 1 });
    assert!(is_dropped(&desk.call(1, write("b"))));
    assert_eq!(desk.model("pad")["body"], "a");
    assert_eq!(desk.question(), None);

    set(&mut desk, true);
    desk.call(1, write("c"));
    assert!(desk.question().is_some(), "a yes from before counts no more");
}

#[test]
fn without_a_door_there_is_nothing_to_switch_on() {
    let mut desk = TestDesk::new();
    assert_eq!(desk.os.outside(), None);
    set(&mut desk, true);
    assert!(desk.os.callers.open.is_none());
}
