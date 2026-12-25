//! What the person sees while the agent works, and what is left of it afterwards.

use os_core::{Conversation, Mode, RunStep, StepKind};

use super::*;
use crate::runtime::schedule::SCHEDULED;

fn reply(text: &str) -> ToolCall {
    ToolCall::Reply { text: text.into() }
}

impl TestDesk {
    /// As if the brain had just said this.
    fn hear(&mut self, progress: Vec<Progress>) {
        let id = self.latest_run().id;
        for progress in progress {
            self.os.show_progress(&id, progress);
        }
    }

    /// What the agent does now.
    #[track_caller]
    fn step(&self) -> RunStep {
        self.latest_run().now().unwrap().clone()
    }
}

fn calling(tool: &str, input: &str) -> Progress {
    Progress::Calling { tool: tool.into(), input: input.into() }
}

#[test]
fn every_step_is_visible_while_it_happens() {
    let (mut desk, _) = desk(vec![vec![shell("echo hi")], vec![reply("Hi.")]]);
    desk.ask("pad", "say hi");
    assert_eq!((desk.step().label.as_str(), desk.step().state), ("Thinking", StepState::Running));
    desk.wait();
    let step = desk.step();
    assert_eq!((step.label.as_str(), step.state), ("Running echo hi", StepState::Asking));
    assert_eq!(step.input, "echo hi");
    desk.now.set(desk.now.get() + 700);
    let (id, ..) = desk.question().unwrap();
    desk.person("desktop", "os.permit", json!({ "arg": id }));
    desk.wait();
    let run = desk.latest_run();
    let steps: Vec<_> = run.steps.iter().map(|it| (it.kind, it.label.as_str(), it.state)).collect();
    let expected = [
        (StepKind::Command, "Ran echo hi", StepState::Done),
        (StepKind::Say, "Answered", StepState::Done),
    ];
    assert_eq!(steps, expected, "thinking that nobody can read leaves nothing");
    assert_eq!((run.steps[0].took_ms, run.steps[0].output.as_str()), (Some(700), "hi"));
    assert_eq!((run.reply.as_str(), run.now()), ("Hi.", None));
    assert!(run.started_ms.is_some() && run.ended_ms.is_some());
}

#[test]
fn the_person_hears_what_the_model_thinks_and_writes() {
    let (mut desk, _) = desk(vec![vec![patch("pad", WORD_COUNT)], vec![reply("There it is.")]]);
    desk.ask("pad", "count the words");
    desk.hear(vec![
        Progress::Thinking("The view needs ".into()),
        Progress::Thinking("a button.".into()),
        calling("patch_window", ""),
        calling("patch_window", "{ \"window_id\": \"pa"),
    ]);
    assert_eq!(desk.step().label, "Writing code");
    desk.hear(vec![calling("patch_window", "d\", \"lua\": \"")]);
    assert_eq!(desk.step().label, "Writing a change for Pad");
    assert_eq!(desk.step().output, "", "thoughts are not for every screen");

    desk.hear(vec![calling("reply", ""), calling("reply", "{ \"text\": \"There it")]);
    assert_eq!(
        (desk.step().label.as_str(), desk.latest_run().reply.as_str()),
        ("Answering", "There it")
    );
    desk.wait();
    let run = desk.os.harness.runs.back().unwrap().clone();
    let labels: Vec<_> = run.steps.iter().map(|step| step.label.as_str()).collect();
    assert_eq!(labels, ["Thought", "Changed Pad", "Answered"]);
    assert_eq!(run.steps[0].output, "The view needs a button.");
    assert_eq!(run.reply, "There it is.");
}

#[test]
fn news_after_the_end_change_nothing() {
    let (mut desk, _) = desk(vec![vec![reply("Hi.")]]);
    desk.ask("pad", "say hi");
    desk.wait();
    let before = desk.latest_run();
    desk.hear(vec![Progress::Thinking("too late".into())]);
    assert_eq!(desk.latest_run(), before);
}

#[test]
fn only_the_app_for_agents_gets_the_details() {
    let long = format!("echo {}", "x".repeat(3000));
    let (mut desk, _) = desk(vec![vec![shell(&long)]]);
    desk.ask("pad", "say x");
    desk.wait();
    let step = desk.step();
    assert!(step.input.len() < 300, "{}", step.input.len());
    assert_eq!(desk.os.system_info().runs, [], "nobody looks at the details");
}

#[test]
fn a_conversation_goes_on_after_a_restart() {
    let store = SharedStore::default();
    let brain = MockBrain::new(vec![vec![patch("pad", WORD_COUNT), reply("It counts now.")]]);
    let mut desk = TestDesk::with_brain(Box::new(store.clone()), Some(Box::new(brain)));
    desk.open("pad");
    desk.ask("pad", "count the words");
    desk.wait();
    drop(desk);

    let brain = MockBrain::new(vec![vec![reply("Blue it is.")]]);
    let seen = brain.seen();
    let mut later = TestDesk::with_brain(Box::new(store), Some(Box::new(brain)));
    assert_eq!(later.latest_run().reply, "It counts now.");
    later.ask("pad", "make it blue");
    later.wait();
    assert_eq!(requests(&seen)[0].earlier[0].reply, "It counts now.");
    assert_eq!(later.os.agent_status().runs.len(), 2);
}

#[test]
fn every_window_and_every_scheduled_task_has_its_own_conversation() {
    let (mut desk, seen) = desk(vec![vec![reply("Hi.")]; 4]);
    desk.ask("pad", "one");
    desk.wait();
    desk.ask("desktop", "two");
    desk.wait();
    let task = json!({ "prompt": "tidy up", "repeat": "daily", "time": "08:00" });
    desk.person("desktop", "os.schedule", task);
    desk.person("desktop", "os.run_scheduled", json!({ "id": 1 }));
    desk.wait();
    desk.person("desktop", "os.run_scheduled", json!({ "id": 1 }));
    desk.wait();
    let earlier: Vec<usize> = requests(&seen).iter().map(|it| it.earlier.len()).collect();
    assert_eq!(earlier, [0, 0, 0, 1], "only the task has run before");
    let conversations = desk.os.agent_status().conversations.into_iter();
    let known: Vec<_> = conversations.map(|Conversation { id, title, .. }| (id, title)).collect();
    let task = format!("{SCHEDULED}1");
    let expected = [("desktop", ""), ("pad", "Pad"), (task.as_str(), "tidy up")];
    assert_eq!(known, expected.map(|(id, title)| (id.to_string(), title.to_string())));

    // Nobody can go on in a window that is gone, but its runs are still there.
    desk.person("pad", "os.close", json!({}));
    let status = desk.os.agent_status();
    assert_eq!((status.conversations.len(), status.runs.len()), (2, 4));
}

#[test]
fn what_the_person_chose_for_a_conversation_lasts_until_the_window_closes_for_good() {
    let store = SharedStore::default();
    let mut desk = TestDesk::with_store(Box::new(store.clone()));
    desk.open("one");
    for id in ["one", "desktop"] {
        desk.os.change_conversation(id, |it| it.mode = Mode::Auto).unwrap();
    }
    drop(desk);
    let mut later = TestDesk::with_store(Box::new(store));
    let modes = |desk: &TestDesk| {
        let conversations = desk.os.agent_status().conversations.into_iter();
        conversations.map(|it| (it.id, it.mode)).collect::<Vec<_>>()
    };
    let expected = [("desktop".to_string(), Mode::Auto), ("one".to_string(), Mode::Auto)];
    assert_eq!(modes(&later), expected, "also when nobody asked anything");
    later.person("one", "os.close", json!({}));
    later.person("desktop", "os.clear_chat", json!({}));
    assert_eq!(modes(&later), [("desktop".to_string(), Mode::Ask)]);
}
