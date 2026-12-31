//! The harness from the outside: a person at a desktop, and a brain with scripted answers.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use os_core::agent::FsOp;
use os_core::{
    AgentRequest, Brain, Command, EventStore, InMemoryEventStore, JournalStep, OsError, Outcome,
    PictureForModel, Progress, Quick, QuickAnswer, Run, StepState, ToolCall, ToolResult, UiNode,
};
use serde_json::{Value, json};

use super::MockBrain;
use super::brains::Seen;
use crate::effects::test_shell::{self, by_system};
use crate::runtime::test_app::{PAD, SharedStore, TestDesk};

mod about_you;
mod clipboard;
mod combined;
mod confined;
mod copies;
mod filling;
mod foreign;
mod helpers;
mod ideas;
mod keeping;
mod lasting;
mod live;
mod modes;
#[cfg(target_os = "linux")]
mod others;
mod pages;
mod papers;
mod pause;
mod review;
mod scheduled;
mod seen;
mod seen_rows;
mod services;
mod skills;
mod together;
mod undo;

const WORD_COUNT: &str = "local old = view
function view(m, default)
  local window = old(m, default)
  table.insert(window.children, Button { id = 'count', label = 'Count' })
  return window
end";

fn patch(window_id: &str, lua: &str) -> ToolCall {
    ToolCall::PatchWindow {
        window_id: window_id.into(),
        lua: lua.into(),
        new_window: false,
        old: String::new(),
    }
}

fn send(window_id: &str, msg_type: &str, payload: Value) -> ToolCall {
    ToolCall::SendMessage { window_id: window_id.into(), msg_type: msg_type.into(), payload }
}

/// A command that writes a file.
fn writes(text: &str, path: &str) -> ToolCall {
    shell(&test_shell::writes(text, path))
}

/// Takes the place away where copies and deleted files go.
fn without_a_trash(desk: &TestDesk) {
    let trash = desk.os.workspace.trash();
    std::fs::remove_dir_all(trash).unwrap();
    std::fs::write(trash, "").unwrap();
}

fn shell(command: &str) -> ToolCall {
    ToolCall::RunCommand { command: command.into(), network: false }
}

fn desk_with(brain: impl Brain + 'static) -> TestDesk {
    let store = Box::new(InMemoryEventStore::default());
    let mut desk = TestDesk::with_brain(store, Some(Box::new(brain)));
    desk.open("pad");
    desk
}

/// A desk with the app `pad`, and what the brain sees.
fn desk(answers: Vec<Vec<ToolCall>>) -> (TestDesk, Arc<Mutex<Seen>>) {
    let brain = MockBrain::new(answers);
    let seen = brain.seen();
    (desk_with(brain), seen)
}

impl TestDesk {
    fn wait(&mut self) {
        assert!(self.os.run_until_idle(Duration::from_secs(20)));
    }

    fn ask(&mut self, window_id: &str, prompt: &str) {
        self.person(window_id, "os.ask", json!({ "prompt": prompt }));
    }

    /// The first request for the window that is not finished.
    fn busy(&self, window_id: &str) -> Option<String> {
        let mut runs = self.os.agent_status().runs.into_iter();
        let is_open = |it: &Run| matches!(it.outcome, Outcome::Waiting | Outcome::Working);
        runs.find(|it| it.window_id == window_id && is_open(it)).map(|it| it.request)
    }

    /// The latest request, as the agent box shows it.
    fn latest_run(&self) -> Run {
        self.os.agent_status().runs.pop().unwrap()
    }

    /// Why the latest request failed.
    fn failure(&self) -> Option<String> {
        match self.latest_run().outcome {
            Outcome::Failed(reason) => Some(reason),
            _ => None,
        }
    }
}

fn requests(seen: &Mutex<Seen>) -> Vec<AgentRequest> {
    seen.lock().unwrap().requests.clone()
}

/// The result of the agent's last step, as its next request shows it.
#[track_caller]
fn last_result(seen: &Mutex<Seen>) -> ToolResult {
    requests(seen).last().unwrap().history.last().unwrap().1.clone()
}

#[test]
fn a_request_becomes_a_patch_that_can_be_undone() {
    let (mut desk, seen) = desk(vec![vec![patch("pad", WORD_COUNT)]]);
    desk.person("pad", "body", json!({ "value": "hello" }));
    desk.ask("pad", "count the words");
    assert_eq!(desk.busy("pad").as_deref(), Some("count the words"));
    desk.wait();
    assert!(desk.window("pad").find("count").is_some());
    assert_eq!((desk.busy("pad"), desk.failure()), (None, None));

    let requests = requests(&seen);
    assert_eq!(requests.len(), 2);
    assert_eq!(requests[0].state, json!({ "body": "hello" }));
    assert_eq!(requests[0].messages, ["body", "clear", "help", "trash"]);
    assert!(!requests[0].ui_tree.to_string().contains("magic_bar"));
    assert!(requests[1].ui_tree.to_string().contains("Count"), "each turn sees the live window");

    desk.person("desktop", "os.undo", json!({}));
    assert!(desk.window("pad").find("count").is_none());
    assert_eq!(desk.model("pad")["body"], "hello");
}

#[test]
fn a_failed_patch_is_reported_and_corrected() {
    let broken = "function view(m)\n  local button = Button { id = 'count' }\nend";
    let answers = vec![vec![patch("pad", broken), shell("true")], vec![patch("pad", WORD_COUNT)]];
    let (mut desk, seen) = desk(answers);
    desk.ask("pad", "count the words");
    desk.wait();

    let requests = requests(&seen);
    let result = &requests[1].history[0].1;
    let text = result.output.as_str().unwrap();
    assert!(
        !result.ok && text.contains(":2:") && text.contains("needs the field `label`"),
        "{text}"
    );
    let (skipped, result) = &requests[1].history[1];
    assert_eq!(skipped, &shell("true"));
    assert!(!result.ok && result.output.as_str().unwrap().starts_with("did not run"));
    assert_eq!(desk.question(), None, "the command after the failure was dropped");
    assert!(desk.window("pad").find("count").is_some());
    assert_eq!(desk.failure(), None);
}

#[test]
fn a_command_waits_for_the_person_and_both_answers_reach_the_brain() {
    for (answer, expected) in [("os.permit", json!("hi\n")), ("os.deny", Value::Null)] {
        let (mut desk, seen) = desk(vec![vec![shell("echo hi")]]);
        desk.ask("pad", "say hi");
        desk.wait();
        let (id, actor, _) = desk.question().unwrap();
        assert_eq!(actor, "agent:salmos");
        assert_eq!(requests(&seen).len(), 1, "the brain waits too");
        assert!(desk.busy("pad").is_some());

        desk.person("desktop", answer, json!({ "arg": id }));
        desk.wait();
        let result = last_result(&seen);
        assert_eq!(result.output["stdout"], expected);
        assert_eq!(result.ok, answer == "os.permit");
        assert_eq!(desk.busy("pad"), None);
        assert_eq!(desk.failure(), None, "a no is not an error that needs a fix");
        let mut events = desk.os.events().map(|event| &event.message);
        let shown = events.find(|message| message.msg_type == "os.result");
        assert_eq!(
            shown.map(|message| &message.payload["stdout"]),
            expected.as_str().map(|_| &expected)
        );
    }
}

#[test]
fn files_go_through_the_same_gate() {
    let ops = |op, path: &str| ToolCall::FsOps {
        op,
        path: path.into(),
        content: "new".into(),
        old: String::new(),
        lines: None,
        to: String::new(),
        words: String::new(),
        page: None,
    };
    let answers = vec![
        vec![ops(FsOp::Write, "b.txt"), ops(FsOp::Read, "b.txt"), ops(FsOp::List, ".")],
        vec![ops(FsOp::Delete, "a.txt")],
    ];
    let (mut desk, seen) = desk(answers);
    desk.write("a.txt", "keep me");
    desk.ask("desktop", "clean up");
    assert_eq!(desk.busy("desktop").as_deref(), Some("clean up"));
    desk.wait();
    assert_eq!(desk.question().unwrap().2, "The agent wants to delete a.txt");
    let history = requests(&seen)[1].history.clone();
    assert!(history.iter().all(|(_, result)| result.ok));
    assert_eq!(history[1].1.output["content"], "new");
    assert_eq!(desk.read("a.txt").unwrap(), "keep me");
}

#[test]
fn words_beside_the_call_that_reads_a_file_are_no_answer() {
    let read = ToolCall::FsOps {
        op: FsOp::Read,
        path: "a.txt".into(),
        content: String::new(),
        old: String::new(),
        lines: None,
        to: String::new(),
        words: String::new(),
        page: None,
    };
    let reply = |text: &str| ToolCall::Reply { text: text.into() };
    let answers = vec![vec![read, reply("I'll compare them.")], vec![reply("It costs 516 less.")]];
    let (mut desk, seen) = desk(answers);
    desk.write("a.txt", "7,308");
    desk.ask("desktop", "which one costs less?");
    desk.wait();
    assert_eq!(desk.latest_run().reply, "It costs 516 less.");
    let history = requests(&seen)[1].history.clone();
    assert_eq!(history[0].1.output["content"], "7,308");
    assert!(!history[1].1.ok, "it hears that nobody got the first words");
}

#[test]
fn errors_name_what_would_have_worked() {
    let inspect = ToolCall::InspectUi { window_id: Some("nope".into()), code_lines: None };
    let schedule = |msg_type: &str| ToolCall::ScheduleEvent {
        window_id: "pad".into(),
        delay_ms: 10,
        msg_type: msg_type.into(),
        payload: Value::Null,
    };
    let cases = [
        (inspect, "no window called `nope`. The open windows are: pad"),
        (patch("nope", ""), "The open windows are: pad"),
        (send("pad", "save", json!({})), "Its messages are: body, clear, help, trash"),
        (send("pad", "body", json!("text")), "must be an object"),
        (send("desktop", "os.open", json!({ "app": "x" })), "The apps are: one, two, weak"),
        (send("desktop", "os.theme", json!({ "id": "x" })), "only upstream, shadcn, salmon, win95"),
        (send("desktop", "os.undo", json!({})), "only a person"),
        (send("pad", "os.ask", json!({ "prompt": "more" })), "only a person"),
        (send("pad", "help", json!({})), "the agent can't ask itself"),
        (schedule("save"), "Its messages are"),
        (schedule("os.permit"), "only a person"),
    ];
    let calls = cases.iter().map(|(call, _)| vec![call.clone()]).collect();
    let (mut desk, seen) = desk(calls);
    desk.ask("pad", "try everything");
    desk.wait();
    let history = requests(&seen).last().unwrap().history.clone();
    assert_eq!(history.len(), cases.len());
    for ((_, result), (call, expected)) in history.iter().zip(&cases) {
        let text = result.output.as_str().unwrap();
        assert!(!result.ok && text.contains(expected), "{call:?}: {text}");
    }
}

#[test]
fn the_agent_uses_apps_and_the_desktop() {
    let answers = vec![vec![
        send("pad", "body", json!({ "value": "written" })),
        send("desktop", "os.open", json!({ "app": "one" })),
        ToolCall::InspectUi { window_id: None, code_lines: None },
    ]];
    let (mut desk, seen) = desk(answers);
    desk.ask("pad", "work");
    desk.wait();
    assert_eq!(desk.model("pad")["body"], "written");
    let history = requests(&seen)[1].history.clone();
    assert_eq!(history[0].1.output, json!({ "state": { "body": "written" } }));
    assert_eq!(history[1].1.output["opened"], "one");
    assert_eq!(history[1].1.output["widgets"]["title"], "Test", "it need not look again");
    let desktop = &history[2].1.output["state"];
    assert_eq!(desktop["windows"][1]["focused"], true);
    assert_eq!(desktop["apps"], json!(["one", "two", "weak"]));
}

#[test]
fn the_agent_waits_for_what_an_app_does_with_its_message() {
    for (answer, file) in [("os.permit", None), ("os.deny", Some("keep me"))] {
        let (mut desk, seen) = desk(vec![vec![send("pad", "trash", Value::Null)]]);
        desk.write("a.txt", "keep me");
        desk.ask("pad", "clean up");
        desk.wait();
        let (id, _, action) = desk.question().unwrap();
        assert_eq!(action, "The agent wants to delete a.txt");
        assert_eq!(requests(&seen).len(), 1, "the brain waits too");

        desk.person("desktop", answer, json!({ "arg": id }));
        desk.wait();
        assert_eq!(desk.read("a.txt").as_deref(), file);
        let result = last_result(&seen);
        assert_eq!(result.ok, answer == "os.permit");
        if !result.ok {
            assert_eq!(result.output, "not allowed: the person said no");
        }
        assert_eq!((desk.busy("pad"), desk.failure()), (None, None));
    }
}

#[test]
fn the_agent_waits_for_a_program_that_an_app_started() {
    let run = json!({ "commands": [{ "cmd": "run_shell", "command": "echo hi" }] });
    let (mut desk, seen) = desk(vec![vec![send("one", "run", run)]]);
    desk.open("one");
    desk.ask("pad", "say hi");
    desk.wait();
    let (id, ..) = desk.question().unwrap();
    desk.person("desktop", "os.permit", json!({ "arg": id }));
    assert_eq!(requests(&seen).len(), 1, "the program is running");
    desk.wait();
    assert_eq!(last_result(&seen).output["state"]["result"]["payload"]["stdout"], "hi\n");
}

#[test]
fn cancel_also_takes_back_the_question_of_an_app() {
    let (mut desk, seen) = desk(vec![vec![send("pad", "trash", Value::Null)]]);
    desk.write("a.txt", "keep me");
    desk.ask("pad", "clean up");
    desk.wait();
    desk.person("pad", "os.cancel", json!({}));
    assert_eq!(desk.question(), None);
    desk.wait();
    assert_eq!((requests(&seen).len(), desk.busy("pad")), (1, None));
}

#[test]
fn the_agent_can_read_the_code_that_agents_wrote() {
    let inspect = |id: &str| ToolCall::InspectUi { window_id: Some(id.into()), code_lines: None };
    let source = "app = { title = 'Tip' }
        function init() return {} end
        function update(m) return m end
        function view() return Window('Tip') end";
    let new_app = ToolCall::PatchWindow {
        window_id: "tip".into(),
        lua: source.into(),
        new_window: true,
        old: String::new(),
    };
    let look =
        vec![new_app, inspect("pad"), patch("pad", WORD_COUNT), inspect("pad"), inspect("tip")];
    let (mut desk, seen) = desk(vec![look]);
    desk.ask("pad", "work");
    desk.wait();
    let code = |step: usize| requests(&seen)[1].history[step].1.output["code"].clone();
    assert_eq!((code(1), code(4)), (json!([PAD]), json!([source])));
    assert_eq!((code(3), json!(requests(&seen)[0].code)), (json!([PAD, WORD_COUNT]), json!([PAD])));
}

#[test]
fn only_what_is_wrong_in_refused_code_is_sent_again() {
    let source = "app = { title = 'Tip' }
        function init() return { n = 0 } end
        function update(m, msg) if msg.type == 'add' then m.n = m.n + nil end return m end
        function view(m) return Window('Tip', { Button { id = 'add', label = 'Add' } }) end";
    let call = |old: &str, lua: &str| {
        let (window_id, lua, old) = ("tip".into(), lua.into(), old.into());
        vec![ToolCall::PatchWindow { window_id, lua, new_window: true, old }]
    };
    let answers = vec![
        call("", source),
        call("m.n - 1", "m.n + 1"),
        call("m.n + nil", "m.n + 1"),
        call("m.n + nil", "m.n + 2"),
    ];
    let (mut desk, seen) = desk(answers);
    desk.ask("pad", "make a counter");
    desk.wait();
    let history = requests(&seen).last().unwrap().history.clone();
    let problem = |step: usize| history[step].1.output.as_str().unwrap_or_default().to_string();
    assert!(problem(0).contains("Pressing `add`") && problem(0).contains("`old`"), "{history:?}");
    assert!(problem(1).contains("doesn't have this text"), "{history:?}");
    assert_eq!(history[2].1.output["opened"], "tip");
    assert!(problem(3).contains("there is none"), "it never opens twice: {history:?}");
    desk.person("tip", "add", json!({}));
    assert_eq!(desk.model("tip")["n"], 1);
}

#[test]
fn the_agent_knows_what_day_it_is() {
    let (mut desk, seen) = desk(vec![]);
    desk.ask("pad", "what day is it?");
    desk.wait();
    let now = &requests(&seen)[0].now;
    assert_eq!(*now, crate::lua::local_time(desk.now.get()).unwrap());
    assert!(now.contains("day 19"), "{now}");
}

#[test]
fn a_scheduled_message_arrives_later() {
    let schedule = ToolCall::ScheduleEvent {
        window_id: "pad".into(),
        delay_ms: 5000,
        msg_type: "body".into(),
        payload: json!({ "value": "later" }),
    };
    let (mut desk, _) = desk(vec![vec![schedule]]);
    desk.ask("pad", "remind me");
    desk.wait();
    assert_eq!(desk.model("pad")["body"], "");
    desk.now.set(desk.now.get() + 5000);
    desk.wait();
    assert_eq!(desk.model("pad")["body"], "later");
}

#[test]
fn the_agent_gives_up_after_too_many_turns() {
    let answers = vec![vec![ToolCall::InspectUi { window_id: None, code_lines: None }]; 50];
    let (mut desk, seen) = desk(answers);
    desk.ask("pad", "think forever");
    desk.wait();
    assert_eq!(requests(&seen).len(), 30);
    let error = desk.failure().unwrap();
    assert_eq!(error, "it was not done after 30 turns");
    assert_eq!(desk.busy("pad"), None);
}

#[test]
fn an_empty_answer_is_not_a_success() {
    let (mut desk, _) = desk(vec![]);
    desk.ask("pad", "help");
    desk.wait();
    assert!(desk.failure().unwrap().contains("without doing anything"));
}

#[test]
fn a_brain_that_crashes_fails_the_task_and_not_the_next_one() {
    struct Fragile(MockBrain);
    impl Brain for Fragile {
        fn quick(
            &mut self,
            _: Quick,
            _: &Value,
            _: &[PictureForModel],
        ) -> Result<QuickAnswer, OsError> {
            panic!("no intuition");
        }
        fn reason(
            &mut self,
            request: &AgentRequest,
            tell: &mut dyn FnMut(Progress),
        ) -> Result<Vec<ToolCall>, OsError> {
            assert!(request.prompt != "boom", "lost my mind");
            self.0.reason(request, tell)
        }
    }
    let mut desk = desk_with(Fragile(MockBrain::new(vec![vec![patch("pad", WORD_COUNT)]])));
    desk.person("pad", "os.suggest", json!({}));
    desk.wait();
    desk.ask("pad", "boom");
    desk.wait();
    let error = desk.failure().unwrap();
    assert!(error.contains("brain error: it crashed: lost my mind"), "{error}");
    assert_eq!(desk.busy("pad"), None);
    desk.ask("pad", "count the words");
    desk.wait();
    assert!(desk.window("pad").find("count").is_some());
}

#[test]
fn cancel_stops_everything_for_the_window() {
    let (mut desk, seen) = desk(vec![vec![shell("echo hi"), patch("pad", WORD_COUNT)]]);
    desk.ask("pad", "first");
    desk.ask("pad", "second");
    desk.wait();
    assert!(desk.question().is_some());
    desk.person("pad", "os.cancel", json!({}));
    assert_eq!(desk.question(), None, "nobody needs the answer anymore");
    desk.wait();
    assert_eq!(requests(&seen).len(), 1);
    assert_eq!((desk.busy("pad"), desk.failure()), (None, None));
    assert!(desk.window("pad").find("count").is_none());
    assert_eq!(desk.os.store().unfinished_steps(), Ok(vec![]));
}

#[test]
fn an_answer_that_comes_after_the_cancel_is_dropped() {
    let (mut desk, _) = desk(vec![vec![patch("pad", WORD_COUNT)], vec![patch("one", "{}")]]);
    desk.open("one");
    desk.ask("pad", "count");
    desk.person("pad", "os.close", json!({}));
    desk.open("pad");
    desk.wait();
    desk.ask("one", "something else");
    desk.wait();
    assert!(desk.window("pad-2").find("count").is_none());
    assert_eq!(desk.busy("pad-2"), None);
    assert!(desk.failure().is_some(), "the next task got the next answer");
}

#[test]
fn requests_queue_up_and_know_the_earlier_ones() {
    let answers =
        vec![vec![patch("pad", WORD_COUNT)], vec![], vec![send("pad", "clear", json!({}))]];
    let (mut desk, seen) = desk(answers);
    desk.ask("pad", "first");
    desk.ask("pad", "second");
    desk.ask("pad", "second");
    desk.wait();
    let requests = requests(&seen);
    let prompts: Vec<_> = requests.iter().map(|request| request.prompt.as_str()).collect();
    assert_eq!(prompts, ["first", "first", "second", "second"], "the same request runs once");
    assert_ne!(requests[1].task_id, requests[2].task_id);
    assert_eq!(requests[2].history, [], "only what it did for this request");
    let [earlier] = &requests[2].earlier[..] else { panic!("{:?}", requests[2].earlier) };
    assert_eq!((earlier.request.as_str(), &earlier.outcome), ("first", &Outcome::Done));
    assert!(earlier.steps[0].starts_with("Changed Pad\ninput: local old"), "{earlier:?}");
    assert!(earlier.steps[0].contains("output: {\"changed\":\"pad\""), "{earlier:?}");
}

#[test]
fn an_endless_conversation_stays_short() {
    let answers = (0..60).map(|turn| match turn % 2 {
        0 => vec![send("pad", "body", json!({ "value": "x".repeat(3000) }))],
        _ => vec![],
    });
    let (mut desk, seen) = desk(answers.collect());
    for number in 0..30 {
        desk.ask("pad", &format!("request {number}"));
        desk.wait();
    }
    let earlier = requests(&seen).last().unwrap().earlier.clone();
    assert_eq!(earlier.last().unwrap().request, "request 28");
    assert!(json!(earlier).to_string().len() < 13_000);
    let runs = desk.os.agent_status().runs.len();
    assert!(runs < 15 && desk.os.store().runs().unwrap().len() == runs, "{runs}");
}

#[test]
fn a_new_app_opens_and_survives_a_restart() {
    let source = "app = { title = 'Counter' }
        function init() return { count = 0 } end
        function update(m, msg) if msg.type == 'add' then m.count = m.count + 1 end return m end
        function view(m) return Window('Counter', { Button { id = 'add', label = m.count } }) end";
    let call = ToolCall::PatchWindow {
        window_id: "counter".into(),
        lua: source.into(),
        new_window: true,
        old: String::new(),
    };
    let brain = MockBrain::new(vec![vec![call]]);
    let seen = brain.seen();
    let store = SharedStore::default();
    let mut desk = TestDesk::with_brain(Box::new(store.clone()), Some(Box::new(brain)));
    desk.ask("desktop", "make a counter");
    desk.wait();
    let output = last_result(&seen).output;
    assert_eq!(
        (&output["opened"], &output["widgets"]["title"]),
        (&json!("counter"), &json!("Counter"))
    );
    desk.person("counter", "add", json!({}));

    let mut later = TestDesk::with_store(Box::new(store));
    later.person("counter", "add", json!({}));
    assert_eq!(later.model("counter")["count"], 2);
    assert!(later.window("counter").find("add").is_some());
}

#[test]
fn a_crash_is_reported_once_and_nothing_runs_again() {
    let store = SharedStore::default();
    let brain = MockBrain::new(vec![vec![shell("echo hi")]]);
    let mut desk = TestDesk::with_brain(Box::new(store.clone()), Some(Box::new(brain)));
    desk.open("pad");
    desk.ask("pad", "say hi");
    desk.wait();
    let unfinished = store.unfinished_steps().unwrap();
    let [JournalStep { task_id, call, .. }] = &unfinished[..] else { panic!("{unfinished:?}") };
    assert_eq!(call, &shell("echo hi"));
    drop(desk); // while the question is on the screen

    let brain = MockBrain::new(vec![]);
    let seen = brain.seen();
    let mut later = TestDesk::with_brain(Box::new(store.clone()), Some(Box::new(brain)));
    later.wait();
    let error = later.failure().unwrap();
    assert!(error.contains("restart interrupted"), "{error}");
    assert_eq!(later.latest_run().request, "say hi");
    assert_eq!((later.question(), later.busy("pad")), (None, None));
    assert!(requests(&seen).is_empty());
    let result = store.steps(task_id).unwrap()[0].result.clone().unwrap();
    assert!(!result.ok && result.output.as_str().unwrap().contains("restart"));

    drop(later);
    let runs = TestDesk::with_store(Box::new(store)).os.agent_status().runs;
    assert_eq!(runs.len(), 1, "it is reported once, and the conversation remembers it");
    let [step] = &runs[0].steps[..] else { panic!("{runs:?}") };
    assert_eq!((step.label.as_str(), step.state), ("Running echo hi", StepState::Failed));
}

#[test]
fn without_a_brain_the_answer_says_so() {
    let mut desk = TestDesk::new();
    desk.open("pad");
    desk.ask("pad", "help");
    assert!(desk.failure().unwrap().contains("Choose one in Settings"));
    assert_eq!(desk.busy("pad"), None);
}

#[test]
fn a_reply_ends_the_request_and_the_box_shows_the_work() {
    let reply = |text: &str| ToolCall::Reply { text: text.into() };
    let answers = vec![
        vec![
            ToolCall::InspectUi { window_id: None, code_lines: None },
            patch("pad", "nonsense("),
            reply("Done."),
        ],
        vec![patch("pad", WORD_COUNT), reply(" There is a Count button now. ")],
        vec![reply("It is empty.")],
    ];
    let (mut desk, seen) = desk(answers);
    desk.ask("pad", "count the words");
    desk.wait();
    let done = desk.latest_run();
    assert_eq!((done.window_title.as_str(), &done.outcome), ("Pad", &Outcome::Done));
    assert_eq!(done.deeds(), ["Changed Pad"], "without looking, failing and talking");
    assert_eq!(done.reply, "There is a Count button now.");
    assert_eq!(requests(&seen).len(), 2, "nobody asks the brain whether it is done");

    desk.ask("pad", "what does it say?");
    desk.wait();
    assert_eq!(desk.latest_run().reply, "It is empty.");
    let earlier = requests(&seen)[2].earlier.clone();
    assert_eq!(earlier[0].reply, "There is a Count button now.", "it knows what it said before");

    desk.person("desktop", "os.clear_chat", json!({}));
    assert_eq!(desk.os.agent_status().runs.len(), 2, "the desktop has a conversation of its own");
    desk.person("pad", "os.clear_chat", json!({}));
    assert_eq!(desk.os.agent_status().runs, []);
    desk.ask("pad", "hello?");
    assert!(desk.busy("pad").is_some());
    desk.wait();
    assert!(requests(&seen)[3].history.is_empty(), "a cleared conversation is forgotten");
}
