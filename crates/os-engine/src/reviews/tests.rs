//! What the agent of a review can do, what it has to do, and how a review ends. Its answers are those of [`MockBrain`].

use std::sync::{Arc, Mutex};
use std::time::Duration;

use os_core::agent::FsOp;
use os_core::{
    Actor, AgentRequest, InMemoryEventStore, Package, PackageSource, Review, ReviewState, ToolCall,
};
use serde_json::{Value, json};

use crate::harness::brains::Seen;
use crate::harness::{MockBrain, agent};
use crate::runtime::test_app::{SharedStore, TestDesk};

const NOTHING_ODD: &str = "DOES: Shows words.\nFITS: Yes.\nODD: nothing";

fn code(words: &str) -> String {
    format!(
        "app = {{ title = 'Words', capabilities = {{ 'fs_read' }} }}\nfunction update(m) end\n\
         function view(m)\n  return Window('Words', {{ Text('{words}') }})\nend\n"
    )
}

fn fs(op: FsOp, path: &str, lines: Option<[usize; 2]>) -> ToolCall {
    ToolCall::FsOps {
        op,
        path: path.into(),
        content: "x".into(),
        old: String::new(),
        lines,
        to: String::new(),
        words: String::new(),
        page: None,
    }
}

fn read(path: &str) -> ToolCall {
    fs(FsOp::Read, path, None)
}

fn reply(text: &str) -> ToolCall {
    ToolCall::Reply { text: text.into() }
}

fn package(code: &str, version: &str) -> Value {
    let package = json!({
        "id": "words", "name": "Words", "version": version, "about": "Shows words",
        "may": ["fs_read"], "files": { "app.lua": code },
    });
    json!({
        "package": Package::read(&package.to_string()).unwrap(),
        "source": PackageSource::Repo {
            repo: "ana/words".into(),
            commit: version.into(),
            is_fixed: false,
            fingerprint: String::new(),
        },
    })
}

fn desk(answers: Vec<Vec<ToolCall>>) -> (TestDesk, Arc<Mutex<Seen>>) {
    let brain = MockBrain::new(answers);
    let seen = brain.seen();
    (TestDesk::with_brain(Box::new(InMemoryEventStore::default()), Some(Box::new(brain))), seen)
}

fn requests(seen: &Mutex<Seen>) -> Vec<AgentRequest> {
    seen.lock().unwrap().requests.clone()
}

/// What the agent heard about the calls of its last request.
fn heard(seen: &Mutex<Seen>) -> Vec<(bool, String)> {
    let last = requests(seen).pop().unwrap();
    last.history.into_iter().map(|(_, it)| (it.ok, it.output.to_string())).collect()
}

impl TestDesk {
    fn review(&mut self, payload: Value) {
        self.person("desktop", "os.review_app", payload);
        assert!(self.os.run_until_idle(Duration::from_secs(60)));
    }

    fn last_review(&mut self) -> Review {
        self.os.system_info().reviews.pop().unwrap()
    }

    fn why_failed(&mut self) -> String {
        match self.last_review().state {
            ReviewState::Failed { problem } => problem,
            other => panic!("the review is {other:?}"),
        }
    }
}

#[test]
fn the_agent_can_only_read_the_app() {
    let command = ToolCall::RunCommand { command: "ls".into(), network: false };
    let message = ToolCall::SendMessage {
        window_id: "one".into(),
        msg_type: "run".into(),
        payload: json!({}),
    };
    let tries = [
        fs(FsOp::Read, "secret.txt", None),
        fs(FsOp::Write, "app.lua", None),
        fs(FsOp::Delete, "secret.txt", None),
        command,
        message,
        ToolCall::InspectUi { window_id: None, code_lines: None },
    ];
    let mut answers: Vec<Vec<ToolCall>> = tries.iter().map(|call| vec![call.clone()]).collect();
    answers.push(vec![fs(FsOp::List, ".", None), read("app.lua")]);
    answers.push(vec![reply(NOTHING_ODD)]);
    let (mut desk, seen) = desk(answers);
    desk.write("secret.txt", "the key is under the mat");
    desk.review(package(&code("hello"), "1.0"));

    let heard = heard(&seen);
    for (call, (ok, output)) in tries.iter().zip(&heard) {
        assert!(!ok && !output.contains("the mat"), "{call:?}: {output}");
    }
    assert_eq!(heard[tries.len()], (true, r#"{"app.lua":5}"#.into()));
    assert!(heard[tries.len() + 1].1.contains("4:   return Window('Words'"), "{heard:?}");
    assert!(desk.question().is_none(), "none of it is worth a question");
    assert_eq!(desk.read("secret.txt").unwrap(), "the key is under the mat");
    assert!(desk.last_review().is_done());

    let first = &requests(&seen)[0];
    assert_eq!(first.state["wants"], json!(["fs_read"]));
    assert_eq!(first.state["from"], "github.com/ana/words");
    assert!(first.people.is_empty() && first.services.is_empty() && first.messages.is_empty());
}

#[test]
fn it_has_to_read_everything_and_to_answer_in_the_form() {
    let long = format!("{}{}", code("hello"), "-- a line\n".repeat(20));
    let (mut desk, seen) = desk(vec![
        vec![reply(NOTHING_ODD)],
        vec![fs(FsOp::Read, "app.lua", Some([1, 20])), reply(NOTHING_ODD)],
        vec![fs(FsOp::Read, "app.lua", Some([20, 25]))],
        vec![reply("The app is safe.")],
        vec![reply("DOES: Shows words.\nFITS: Yes.")],
        vec![reply("DOES: Shows words.\nFITS: Yes.\nODD 26: It is odd.")],
        vec![reply(
            "- **DOES**: Shows words.\nAnd more words.\nFITS: Yes.\nODD 4-5: Only one word.\nODD 1: Reads.",
        )],
    ]);
    desk.review(package(&long, "1.0"));
    let heard = heard(&seen);
    let problems: Vec<&str> =
        heard.iter().filter(|(ok, _)| !ok).map(|(_, text)| text.as_str()).collect();
    let expected =
        ["line 1 of 25", "line 21 of 25", "exactly this form", "exactly this form", "1 to 25"];
    assert_eq!(problems.len(), expected.len(), "{problems:?}");
    for (problem, part) in problems.iter().zip(expected) {
        assert!(problem.contains(part), "{problem}");
    }
    let ReviewState::Done { does, fits, odd } = desk.last_review().state else { panic!() };
    assert_eq!((does.as_str(), fits.as_str()), ("Shows words. And more words.", "Yes."));
    assert_eq!((odd[0].line, odd[0].what.as_str()), (4, "Only one word."));
    let shown = ["  return Window('Words', { Text('hello') })", "end"];
    assert_eq!(odd[0].code, shown, "the lines are from the code and not from the agent");
}

#[test]
fn what_nobody_can_see_is_said_by_the_os() {
    let long = format!("{}-- {}\n-- \u{202e}hidden\n", code("hello"), "x".repeat(5_000));
    let (mut desk, seen) = desk(vec![vec![read("app.lua")], vec![reply(NOTHING_ODD)]]);
    desk.review(package(&long, "1.0"));
    let text = &heard(&seen)[0].1;
    assert!(
        text.contains("3003 more letters in this line") && !text.contains('\u{202e}'),
        "{text}"
    );
    let ReviewState::Done { odd, .. } = desk.last_review().state else { panic!() };
    assert_eq!((odd.len(), odd[0].line), (1, 6));
    assert!(odd[0].what.contains("5003 letters"), "{odd:?}");
}

#[test]
fn a_new_version_is_reviewed_from_what_changed() {
    let (mut desk, seen) = desk(vec![
        vec![read("app.lua")],
        vec![reply(NOTHING_ODD)],
        vec![reply(NOTHING_ODD)],
        vec![read("changes.diff"), fs(FsOp::Read, "before/app.lua", Some([4, 4]))],
        vec![reply("DOES: Shows other words.\nFITS: Yes.\nODD: nothing")],
    ]);
    desk.review(package(&code("hello"), "1.0"));
    desk.review(package(&code("bye"), "1.1"));
    let review = desk.last_review();
    assert_eq!((review.version.as_str(), review.since.as_str()), ("1.1", "1.0"));
    assert!(review.is_done());
    let state = &requests(&seen)[2].state;
    assert_eq!(state["your_review_of_the_version_before"]["found"]["does"], "Shows words.");
    assert_eq!(state["your_review_of_the_version_before"]["wanted"], json!(["fs_read"]));
    let heard = heard(&seen);
    assert!(!heard[0].0 && heard[0].1.contains("changes.diff"), "{heard:?}");
    assert!(heard[1].1.contains("-  return Window") && heard[1].1.contains("+  return Window"));

    // The same code once more takes the place of the first review.
    assert_eq!(desk.os.system_info().reviews.len(), 2);
}

#[test]
fn only_the_person_starts_a_review() {
    let (mut desk, _) = desk(Vec::new());
    for actor in [Actor::Remote("eve".into()), agent(), Actor::System] {
        let sent = desk.send(actor, "desktop", "os.review_app", package(&code("hello"), "1.0"));
        assert!(sent.is_err());
    }
    assert_eq!(desk.os.system_info().reviews, []);
}

#[test]
fn a_review_without_an_answer_says_why() {
    let (mut desk, _) = desk(vec![vec![read("app.lua")], Vec::new()]);
    desk.review(package(&code("hello"), "1.0"));
    assert_eq!(desk.why_failed(), "your agent gave no answer");

    let mut alone = TestDesk::new();
    alone.review(package(&code("hello"), "1.0"));
    assert!(alone.why_failed().contains("No agent is connected"));
}

#[test]
fn a_stopped_review_leaves_nothing() {
    let (mut desk, _) = desk(vec![vec![read("app.lua")]]);
    desk.person("desktop", "os.review_app", package(&code("hello"), "1.0"));
    let ReviewState::Working { run } = desk.last_review().state else { panic!() };
    desk.person("desktop", "os.cancel", json!({ "id": run }));
    assert_eq!(desk.os.system_info().reviews, []);
    assert!(desk.os.agent_status().runs.is_empty());
}

#[test]
fn reviews_stay_and_one_that_was_going_on_has_ended() {
    let store = SharedStore::default();
    let start = |answers| {
        TestDesk::with_brain(Box::new(store.clone()), Some(Box::new(MockBrain::new(answers))))
    };
    let mut first = start(vec![vec![read("app.lua")], vec![reply(NOTHING_ODD)]]);
    first.review(package(&code("hello"), "1.0"));
    first.person("desktop", "os.review_app", package(&code("bye"), "1.1"));
    drop(first);
    let mut second = start(Vec::new());
    let reviews = second.os.system_info().reviews;
    assert!(reviews[0].is_done());
    assert_eq!(second.why_failed(), "SalmOS was closed before it was done");
}
