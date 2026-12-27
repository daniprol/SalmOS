//! The window with runs that the test made up, so that helpers and every state are in it.

use os_core::ui::{Stage, StepItem};
use os_core::{Actor, Outcome, PlanItem, RunStep, StepKind, StepState, Used};

use super::*;

fn step(label: &str, state: StepState) -> RunStep {
    let (input, output) = (String::new(), format!("result of {label}"));
    let (kind, label) = (StepKind::File, label.into());
    RunStep { kind, label, state, at_ms: 60_000, took_ms: None, input, output }
}

fn run(id: &str, outcome: Outcome) -> Run {
    let used = Used { calls: 1, cost_usd: 0.1, input_tokens: 1000, ..Used::default() };
    let (id, request) = (id.into(), format!("request {id}"));
    Run { id, request, outcome, used, started_ms: Some(10_000), ..Run::default() }
}

fn helper(name: &str, outcome: Outcome) -> Run {
    Run { parent: Some("app".into()), name: name.into(), ..run(name, outcome) }
}

/// One old request, one that works with two helpers, and one that came last.
fn agents() -> Agents {
    let old = Run { ended_ms: Some(19_000), can_undo: true, ..run("old", Outcome::Done) };
    let plan = [("Draw", true), ("Test", false), ("Install", false)];
    let app = Run {
        plan: plan.map(|(text, done)| PlanItem { text: text.into(), done }).to_vec(),
        steps: vec![step("Wrote a.lua", StepState::Done), step("Testing", StepState::Running)],
        ..run("app", Outcome::Working)
    };
    let asking = Run {
        steps: vec![step("Deleting b.txt", StepState::Asking)],
        ..helper("Tidy", Outcome::Working)
    };
    let failed = helper("Search", Outcome::Failed("no connection".into()));
    let last = Run { started_ms: None, ..run("last", Outcome::Waiting) };
    let mut agents = Agents::default();
    agents.observe(&SystemInfo {
        runs: vec![old, app, asking, failed, last],
        work: Work { now_ms: 110_000, ..Work::default() },
        agent: Some("a model".into()),
        ..SystemInfo::default()
    });
    agents
}

impl Agents {
    fn gets(&mut self, msg_type: &str, payload: Value) -> Vec<Command> {
        self.update(Message::new(Actor::Human, "agents", msg_type, payload))
    }

    fn picks(&mut self, id: &str) {
        let index = self.lines().iter().position(|(run, _)| run.id == id).unwrap();
        self.gets("run", json!({ "index": index }));
    }

    fn sees(&self, words: &str) -> bool {
        serde_json::to_string(&self.view()).unwrap().contains(words)
    }

    /// `(stage, label, detail, depth)` of each line.
    fn items(&self, id: &str) -> Vec<(Stage, String, String, u8)> {
        let view = self.view();
        let Some(UiNode::Steps { items, .. }) = view.find(id) else { panic!("no `{id}`") };
        let line = |StepItem { stage, label, detail, depth }: &StepItem| {
            (*stage, label.clone(), detail.clone(), *depth)
        };
        items.iter().map(line).collect()
    }
}

#[test]
fn helpers_are_below_their_run_and_the_newest_request_is_first() {
    let line =
        |stage, label: &str, detail: &str, depth| (stage, label.into(), detail.into(), depth);
    assert_eq!(
        agents().items("run"),
        [
            line(Stage::Waiting, "request last", "", 0),
            line(Stage::Working, "request app", "1:40", 0),
            line(Stage::Asking, "Tidy", "1:40", 1),
            line(Stage::Failed, "Search", "1:40", 1),
            line(Stage::Done, "request old", "9 s", 0),
        ]
    );
    assert!(agents().sees("1 agent works, 1 asks you something"));
}

#[test]
fn a_run_shows_its_plan_its_steps_and_what_it_used_with_its_helpers() {
    let mut agents = agents();
    agents.picks("app");
    let stages = |lines: Vec<(Stage, String, String, u8)>| -> Vec<Stage> {
        lines.into_iter().map(|line| line.0).collect()
    };
    assert_eq!(stages(agents.items("plan")), [Stage::Done, Stage::Working, Stage::Waiting]);
    assert_eq!(stages(agents.items("step")), [Stage::Done, Stage::Working]);
    assert!(agents.sees("1:40 · 3 k tokens · $0.30 · 2 helpers"));

    agents.gets("step", json!({ "index": 0 }));
    assert!(agents.sees("result of Wrote a.lua"));
    agents.gets("step", json!({ "index": 0 }));
    assert!(!agents.sees("result of Wrote a.lua"));

    agents.gets("show", json!({ "run": "Search" }));
    assert!(agents.sees("no connection"));
}

#[test]
fn the_buttons_are_about_the_chosen_run() {
    let mut agents = agents();
    let command = |name: &str, id: &str| send(name, json!({ "arg": id, "id": id }));
    let is_on = |agents: &Agents, button: &str| {
        matches!(agents.view().find(button), Some(UiNode::Button { disabled: false, .. }))
    };
    agents.picks("app");
    assert!(is_on(&agents, "stop") && is_on(&agents, "pause") && !is_on(&agents, "undo"));
    assert_eq!(agents.gets("stop", json!({})), [command("os.cancel", "app")]);
    assert_eq!(agents.gets("pause", json!({})), [command("os.pause_agent", "app")]);
    agents.runs[1].paused = true;
    assert_eq!(agents.items("run")[1].0, Stage::Paused);
    assert_eq!(agents.gets("pause", json!({})), [command("os.resume_agent", "app")]);

    agents.picks("old");
    assert!(is_on(&agents, "undo") && !is_on(&agents, "stop"));
    assert_eq!(agents.gets("undo", json!({})), [command("os.undo_run", "old")]);
}

#[test]
fn an_app_comes_from_a_run_that_did_something() {
    let mut agents = agents();
    let is_on = |agents: &Agents, button: &str| {
        matches!(agents.view().find(button), Some(UiNode::Button { disabled: false, .. }))
    };
    agents.picks("app");
    assert!(agents.view().find("make_app").is_none(), "it still works");
    agents.picks("old");
    assert!(agents.view().find("make_app").is_some() && !is_on(&agents, "make_app"));
    agents.gets("make_app", json!({}));
    assert!(agents.view().find("wish").is_none(), "it did nothing that an app could do again");

    agents.runs[0].steps = vec![step("Wrote a.txt", StepState::Done)];
    agents.gets("make_app", json!({}));
    agents.gets("wish", json!({ "value": "the month" }));
    let guest = Message::new(Actor::Remote("ana".into()), "agents", "make", json!({}));
    assert_eq!(agents.update(guest), []);
    // Another run in between has no question.
    agents.picks("last");
    assert!(agents.view().find("wish").is_none());
    agents.picks("old");
    let order = json!({ "run": "old", "goal": "the month" });
    assert_eq!(agents.gets("make", json!({})), [send("os.build", order)]);
    assert_eq!(agents.gets("make", json!({})), [], "only once");

    agents.runs[0].build = Some("old-app".into());
    assert!(agents.view().find("make_app").is_none() && is_on(&agents, "see_app"));
    agents.gets("see_app", json!({}));
    assert_eq!(agents.page, Page::Builds);
}

#[test]
fn without_a_run_it_says_what_to_do() {
    let mut agents = Agents::default();
    assert!(agents.sees("Choose one in Settings"));
    agents.observe(&SystemInfo { agent: Some("a model".into()), ..SystemInfo::default() });
    assert!(agents.sees("Ask the agent for something"));
    assert_eq!(agents.gets("stop", json!({})), []);
}
