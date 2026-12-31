//! An agent with scripted answers writes an app: what it sees, what it can't do, and how it ends.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use os_core::agent::FsOp;
use os_core::{AgentRequest, BuildState, InMemoryEventStore, ToolCall, UiNode};
use serde_json::{Value, json};

use crate::harness::MockBrain;
use crate::harness::brains::Seen;
use crate::runtime::test_app::TestDesk;
use crate::services::tests::added::connect_added;

pub(super) const COUNTER: &str = r#"app = { title = "Counter", icon = "notes" }
function init() return { n = 0 } end
function update(m, msg)
  if msg.type == "add" then m.n = m.n + 1 end
  return m
end
function view(m) return Window("Counter", { Text("Count " .. m.n), Button("add", "Add") }) end
"#;

pub(super) const TESTS: &str = r#"test("counts", function(app)
  app:send("add")
  assert(app:shows("Count 1"))
end)
"#;

pub(super) fn file(op: FsOp, path: &str, old: &str, content: &str) -> ToolCall {
    ToolCall::FsOps {
        op,
        path: path.into(),
        content: content.into(),
        old: old.into(),
        lines: None,
        to: String::new(),
        words: String::new(),
        page: None,
    }
}

pub(super) fn write(path: &str, content: &str) -> ToolCall {
    file(FsOp::Write, path, "", content)
}

pub(super) fn reply(text: &str) -> ToolCall {
    ToolCall::Reply { text: text.into() }
}

pub(super) fn check() -> ToolCall {
    ToolCall::CheckApp {}
}

/// A desk with an agent that gives these answers, and what it is asked.
pub(super) fn desk(answers: Vec<Vec<ToolCall>>) -> (TestDesk, Arc<Mutex<Seen>>) {
    let brain = MockBrain::new(answers);
    let seen = brain.seen();
    let store = Box::new(InMemoryEventStore::default());
    (TestDesk::with_brain(store, Some(Box::new(brain))), seen)
}

pub(super) fn requests(seen: &Mutex<Seen>) -> Vec<AgentRequest> {
    seen.lock().unwrap().requests.clone()
}

/// What the agent heard of the step `index` of its request.
pub(super) fn heard(request: &AgentRequest, index: usize) -> (bool, String) {
    let result = &request.history[index].1;
    (result.ok, result.output.to_string())
}

impl TestDesk {
    pub(super) fn order(&mut self, goal: &str) {
        self.person("desktop", "os.build", json!({ "goal": goal, "name": "Counter" }));
        self.wait_for_agent();
    }

    pub(super) fn wait_for_agent(&mut self) {
        assert!(self.os.run_until_idle(Duration::from_secs(60)));
    }

    fn why_stopped(&self, id: &str) -> String {
        match self.build(id).state {
            BuildState::Stopped { why } => why,
            other => panic!("the build is {other:?}"),
        }
    }
}

#[test]
fn an_agent_writes_checks_and_repairs_an_app_until_it_is_ready() {
    let broken = COUNTER.replace("m.n + 1", "m.n + 2");
    let (mut desk, seen) = desk(vec![
        vec![write("main.lua", &broken), write("tests.lua", TESTS)],
        vec![check()],
        vec![file(FsOp::Edit, "main.lua", "m.n + 2", "m.n + 1"), check()],
        vec![reply("Count things with one button.")],
    ]);
    desk.order("count things");

    let build = desk.build("counter");
    assert_eq!(build.state, BuildState::Ready, "{:?}", build.checks);
    assert_eq!(build.summary, "Count things with one button.");
    let run = desk.os.agent_status().runs.pop().unwrap();
    assert_eq!((build.run, run.window_id.as_str()), (Some(run.id), "build:counter"));

    let requests = requests(&seen);
    assert_eq!(requests.len(), 4);
    let first_look = &requests[1].state;
    assert_eq!(first_look["goal"], "count things");
    assert_eq!(first_look["files"]["main.lua"], broken.as_str());
    let written = requests[1].history[0].0.clone();
    assert_eq!(written, write("main.lua", "<<now in STATE>>"), "the code is there only once");
    let (ok, problems) = heard(&requests[2], 2);
    assert!(ok && problems.contains("counts"), "{problems}");
    assert_eq!(requests[2].state["last_check"]["passed"], 0);
    assert!(requests[2].ui_tree.to_string().contains("Count 0"), "it sees the app as well");
    assert_eq!(requests[3].state["last_check"]["problems"], json!([]));
}

#[test]
fn nothing_is_installed_and_no_window_opens_when_a_build_ends() {
    let (mut desk, _) = desk(vec![
        vec![write("main.lua", COUNTER), write("tests.lua", TESTS), check()],
        vec![reply("Done")],
    ]);
    let before = desk.real_files();
    desk.order("count things");
    assert_eq!(desk.build("counter").state, BuildState::Ready);
    assert!(desk.os.desktop().windows.is_empty());
    assert_eq!(desk.real_files(), before);
    assert!(!desk.folder.path().join("drawer/counter.lua").exists());
}

#[test]
fn an_agent_can_say_only_once_that_unchecked_code_is_done() {
    let (mut desk, seen) =
        desk(vec![vec![write("main.lua", COUNTER)], vec![reply("Done")], vec![reply("Done!")]]);
    desk.order("count things");
    let (ok, why) = heard(&requests(&seen)[2], 1);
    assert!(!ok && why.contains("not checked since its last change"), "{why}");
    assert_eq!(desk.why_stopped("counter"), "the agent ended before all checks passed");
    assert!(desk.install("counter").is_err());

    // It hears no, and has nothing more to say.
    let (mut desk, _) = self::desk(vec![vec![write("main.lua", COUNTER)], vec![reply("Done")]]);
    desk.order("count things");
    assert_eq!(desk.why_stopped("counter"), "the agent ended before the app was ready");
}

#[test]
fn a_mistake_in_the_grammar_is_said_right_away() {
    let (mut desk, seen) = desk(vec![vec![write("main.lua", "function init( return {} end")]]);
    desk.order("count things");
    let (ok, mistakes) = heard(&requests(&seen)[1], 0);
    assert!(ok && mistakes.contains("main.lua:1"), "{mistakes}");
}

#[test]
fn an_agent_of_a_build_can_reach_nothing_of_the_person() {
    let calls = [
        ToolCall::RunCommand { command: "echo mine > plan.txt".into(), network: false },
        ToolCall::SendMessage {
            window_id: "desktop".into(),
            msg_type: "os.install_build".into(),
            payload: json!({ "build": "counter", "version": 1 }),
        },
        ToolCall::PatchWindow {
            window_id: "one".into(),
            lua: String::new(),
            new_window: true,
            old: String::new(),
        },
        ToolCall::StartBuild {
            name: "Another".into(),
            goal: "more".into(),
            app: None,
            samples: Vec::new(),
        },
        file(FsOp::Read, "../../home/plan.txt", "", ""),
        file(FsOp::Delete, "plan.txt", "", ""),
        write("../plan.txt", "mine"),
    ];
    let (mut desk, seen) = desk(calls.iter().map(|call| vec![call.clone()]).collect());
    desk.write("plan.txt", "from the person");
    let before = desk.real_files();
    desk.order("take everything");
    let last = requests(&seen).pop().unwrap();
    assert_eq!(last.history.len(), calls.len());
    for (call, result) in &last.history {
        assert!(!result.ok, "{call:?}");
    }
    assert_eq!(desk.real_files(), before);
    assert_eq!(desk.question(), None, "nobody asks for something that can't happen");
    assert_eq!(desk.os.system_info().builds.len(), 1);
}

#[test]
fn an_agent_that_talks_with_the_person_hands_the_work_on_with_copies_of_files() {
    let start = |samples: &[&str]| ToolCall::StartBuild {
        name: "Counter".into(),
        goal: "count the plans".into(),
        app: None,
        samples: samples.iter().map(|path| path.to_string()).collect(),
    };
    let (mut desk, seen) = desk(vec![vec![start(&["gone.txt"])], vec![start(&["plan.txt"])]]);
    desk.write("plan.txt", "one plan");
    desk.person("desktop", "os.ask", json!({ "prompt": "make me a counter" }));
    desk.wait_for_agent();
    // The two agents work at the same time.
    let (of_build, talk): (Vec<_>, Vec<_>) =
        requests(&seen).into_iter().partition(|it| it.window_id == "build:counter");
    assert!(!heard(&talk[1], 0).0, "a file that isn't there starts nothing");
    let (ok, started) = heard(&talk[2], 1);
    assert!(ok && started.contains(r#""build":"counter""#), "{started}");
    assert_eq!(of_build[0].state["files"], json!({ "samples/plan.txt": "one plan" }));
    assert_eq!(desk.os.system_info().builds.len(), 1);
}

#[test]
fn the_person_can_ask_for_changes_of_a_finished_app() {
    let (mut desk, seen) = desk(vec![
        vec![write("main.lua", COUNTER), write("tests.lua", TESTS), check()],
        vec![reply("Done")],
        vec![file(FsOp::Edit, "main.lua", "\"Add\"", "\"More\""), check()],
        vec![reply("The button is More now")],
    ]);
    desk.order("count things");
    let version = desk.build("counter").version;
    let change = json!({ "build": "counter", "prompt": "call the button More" });
    desk.person("desktop", "os.change_build", change.clone());
    let twice = desk.send(os_core::Actor::Human, "desktop", "os.change_build", change);
    assert!(twice.unwrap_err().to_string().contains("still works on it"));
    desk.wait_for_agent();
    let build = desk.build("counter");
    assert_eq!(build.state, BuildState::Ready);
    assert!(build.version > version);
    assert_eq!(requests(&seen)[2].prompt, "call the button More");
}

#[test]
fn what_the_person_asks_for_while_they_try_the_app_changes_the_build() {
    let broken = COUNTER.replace("m.n = m.n + 1", "m.n = m.n + nothing.here");
    let (mut desk, seen) = desk(vec![
        vec![write("main.lua", &broken), reply("Done")],
        vec![reply("Done")],
        vec![file(FsOp::Edit, "main.lua", "nothing.here", "1"), write("tests.lua", TESTS)],
        vec![check()],
        vec![reply("Repaired")],
        vec![file(FsOp::Edit, "main.lua", "\"Add\"", "\"More\""), check(), reply("Done")],
    ]);
    desk.order("count things");
    desk.person("desktop", "os.try_build", json!({ "build": "counter" }));
    let trial = "trial-counter";
    desk.person(trial, "add", json!({}));
    assert!(desk.window(trial).find("os.fix").is_some());
    desk.person(trial, "os.fix", json!({}));
    desk.wait_for_agent();
    let error = requests(&seen)[2].input.clone().unwrap();
    assert!(error.contains("main.lua:4"), "{error}");
    assert_eq!(desk.build("counter").state, BuildState::Ready);

    desk.person(trial, "os.ask", json!({ "prompt": "call the button More" }));
    desk.wait_for_agent();
    let UiNode::Button { label, .. } = desk.window(trial).find("add").unwrap().clone() else {
        panic!("no button")
    };
    assert_eq!(label, "More", "the open trial shows the new version");
    let guest = os_core::Actor::Remote("ana".into());
    assert!(desk.send(guest, trial, "os.fix", json!({})).is_err());
}

#[test]
fn an_agent_that_is_stopped_leaves_a_build_that_can_go_on() {
    let (mut desk, _) = desk(vec![vec![write("main.lua", COUNTER)], vec![check()]]);
    desk.person("desktop", "os.build", json!({ "goal": "count things", "name": "Counter" }));
    let run = desk.build("counter").run.unwrap();
    desk.person("desktop", "os.cancel", json!({ "id": run }));
    desk.wait_for_agent();
    assert_eq!(desk.why_stopped("counter"), "you stopped it");
}

#[test]
fn a_build_needs_a_goal_and_an_agent() {
    let mut without = TestDesk::new();
    let goal = json!({ "goal": "count things" });
    let send = |desk: &mut TestDesk, payload: Value| {
        desk.send(os_core::Actor::Human, "desktop", "os.build", payload)
            .map_err(|it| it.to_string())
    };
    assert!(send(&mut without, goal.clone()).unwrap_err().contains("no agent is connected"));
    let (mut desk, _) = desk(Vec::new());
    assert!(send(&mut desk, json!({ "goal": "  " })).unwrap_err().contains("needs `goal`"));
    send(&mut desk, goal).unwrap();
    assert_eq!(desk.build("count-things").title, "count things");
}

#[test]
fn a_new_version_without_a_name_has_that_of_its_app() {
    let (mut desk, _) = desk(vec![vec![reply("Done.")]]);
    let first = desk.finished_build();
    desk.install(&first).unwrap();
    let order = json!({ "goal": "a new version that can search", "app": "diary" });
    desk.person("desktop", "os.build", order);
    assert_eq!(desk.build("diary-2").title, "Diary");
}

#[test]
fn it_can_look_up_the_tools_of_an_added_server_but_not_use_them() {
    let find = ToolCall::FindTools { query: "search pages".into() };
    let name = "notion.notion-search".into();
    let search = ToolCall::UseService { name, arguments: json!({ "query": "plan" }) };
    let (mut desk, seen) = desk(vec![vec![find], vec![search], vec![reply("Done.")]]);
    connect_added(&mut desk.os);
    desk.order("search my pages");
    let last = requests(&seen).pop().unwrap();
    assert!(heard(&last, 0).1.contains("query: string"), "{:?}", heard(&last, 0));
    assert!(heard(&last, 1).1.contains("you work on a build now"), "{:?}", heard(&last, 1));
}
