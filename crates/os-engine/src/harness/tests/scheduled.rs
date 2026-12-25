//! Tasks that run at a certain time, and what they may do when nobody is there.

use os_core::{Actor, Command, Repeat, ScheduledTask};

use super::*;
use crate::lua::local_time;

const DAY: u64 = 24 * 60 * 60 * 1000;

fn reply(text: &str) -> ToolCall {
    ToolCall::Reply { text: text.into() }
}

/// A task for every day.
fn daily(prompt: &str) -> Value {
    json!({ "prompt": prompt, "repeat": "daily", "time": "08:00" })
}

impl TestDesk {
    fn tasks(&self) -> Vec<ScheduledTask> {
        self.os.system_info().schedule
    }

    fn last_run(&self) -> (Outcome, String) {
        let last = self.tasks()[0].last.clone().unwrap();
        (last.outcome, last.reply)
    }

    /// Turns the clock to the moment when the first task is due.
    fn sleep_until_due(&mut self) {
        self.now.set(self.tasks()[0].next_ms.unwrap());
        self.os.tick();
        self.wait();
    }
}

#[test]
fn a_task_runs_every_day_and_its_answer_is_kept() {
    let (mut desk, seen) = desk(vec![vec![reply("All tidy")], vec![reply("Tidy again")]]);
    desk.person("desktop", "os.schedule", daily("tidy up"));
    let first = desk.tasks()[0].next_ms.unwrap();
    assert!(local_time(first).unwrap().ends_with(" 08:00"));
    desk.now.set(first - 1000);
    desk.os.tick();
    assert_eq!(desk.tasks()[0].last, None, "it is not due yet");

    desk.sleep_until_due();
    assert_eq!(desk.last_run(), (Outcome::Done, "All tidy".into()));
    assert_eq!(desk.tasks()[0].next_ms, Some(first + DAY));
    assert!(requests(&seen)[0].background, "the brain knows that nobody typed it");
    desk.sleep_until_due();
    assert_eq!(desk.last_run().1, "Tidy again");

    desk.ask("desktop", "hello");
    desk.wait();
    assert!(!requests(&seen)[2].background);
}

#[test]
fn what_needs_a_yes_waits_for_the_person_and_does_not_pile_up() {
    let (mut desk, seen) = desk(vec![vec![shell("echo hi")], vec![reply("Done")]]);
    desk.person("desktop", "os.schedule", daily("say hi"));
    desk.sleep_until_due();
    let (id, actor, _) = desk.question().unwrap();
    assert_eq!(actor, "agent:salmos");
    desk.sleep_until_due();
    desk.sleep_until_due();
    assert_eq!(requests(&seen).len(), 1, "the task still waits, so it did not start again");
    assert_eq!(desk.last_run().0, Outcome::Waiting);

    desk.person("desktop", "os.permit", json!({ "arg": id }));
    desk.wait();
    assert_eq!(last_result(&seen).output["stdout"], "hi\n");
    assert_eq!((desk.last_run().0, desk.question()), (Outcome::Done, None));
}

#[test]
fn a_task_leaves_the_undone_future_of_a_person_alone() {
    let (mut desk, seen) = desk(vec![vec![patch("pad", WORD_COUNT)], vec![]]);
    desk.person("desktop", "os.schedule", daily("count"));
    desk.person("pad", "body", json!({ "value": "hello" }));
    desk.person("desktop", "os.undo", json!({}));
    desk.sleep_until_due();
    assert!(!last_result(&seen).ok);
    desk.person("desktop", "os.redo", json!({}));
    assert_eq!(desk.model("pad")["body"], "hello");
}

#[test]
fn what_was_missed_runs_once_after_the_next_start() {
    let store = SharedStore::default();
    let mut desk = TestDesk::with_brain(Box::new(store.clone()), None);
    desk.person("desktop", "os.schedule", daily("tidy up"));
    drop(desk);

    let brain = MockBrain::new(vec![vec![reply("Tidy")], vec![reply("Too much")]]);
    let seen = brain.seen();
    let mut later = TestDesk::with_brain(Box::new(store), Some(Box::new(brain)));
    later.now.set(5 * DAY);
    later.os.tick();
    later.wait();
    later.os.tick();
    later.wait();
    assert_eq!(requests(&seen).len(), 1);
    assert!(later.tasks()[0].next_ms.unwrap() > 5 * DAY);
}

#[test]
fn a_run_that_a_restart_interrupted_is_not_shown_as_running() {
    let store = SharedStore::default();
    let brain = MockBrain::new(vec![vec![shell("echo hi")]]);
    let mut desk = TestDesk::with_brain(Box::new(store.clone()), Some(Box::new(brain)));
    desk.person("desktop", "os.schedule", daily("say hi"));
    desk.person("desktop", "os.run_scheduled", json!({ "id": 1 }));
    desk.wait();
    drop(desk);
    let later = TestDesk::with_store(Box::new(store));
    let (Outcome::Failed(reason), _) = later.last_run() else { panic!("not failed") };
    assert!(reason.contains("restart"), "{reason}");
}

#[test]
fn a_task_for_once_turns_itself_off() {
    let (mut desk, _) = desk(vec![vec![reply("Hello")]]);
    desk.person("desktop", "os.schedule", json!({ "prompt": "greet me", "time": "7:30" }));
    assert_eq!(desk.tasks()[0].plan.repeat, Repeat::Once);
    desk.sleep_until_due();
    assert_eq!((desk.tasks()[0].on, desk.tasks()[0].next_ms), (false, None));
    assert_eq!(desk.last_run().1, "Hello");
}

#[test]
fn a_person_changes_switches_and_deletes_tasks() {
    let (mut desk, _) = desk(vec![vec![shell("echo hi")]]);
    desk.person("desktop", "os.schedule", daily("one"));
    desk.person("desktop", "os.schedule_switch", json!({ "arg": "1", "checked": false }));
    assert_eq!((desk.tasks()[0].on, desk.tasks()[0].next_ms), (false, None));
    let changed = json!({ "id": 1, "prompt": "two", "repeat": "hourly", "time": "00:15" });
    desk.person("desktop", "os.schedule", changed);
    let [task] = &desk.tasks()[..] else { panic!("not one task") };
    assert_eq!((task.plan.prompt.as_str(), task.next_ms), ("two", None), "it is still off");
    desk.person("desktop", "os.schedule_switch", json!({ "id": 1, "checked": true }));
    assert!(desk.tasks()[0].next_ms.unwrap() - desk.now.get() <= 60 * 60 * 1000);

    desk.person("desktop", "os.run_scheduled", json!({ "id": 1 }));
    desk.wait();
    desk.person("desktop", "os.cancel", json!({}));
    assert_eq!(desk.last_run().0, Outcome::Stopped);
    desk.person("desktop", "os.unschedule", json!({ "id": 1 }));
    assert_eq!(desk.tasks(), []);
    let gone = desk.send(Actor::Human, "desktop", "os.unschedule", json!({ "id": 1 }));
    assert!(gone.unwrap_err().to_string().contains("no such task"));
    desk.person("desktop", "os.schedule", daily("three"));
    assert_eq!(desk.tasks()[0].id, 2, "a number is never used twice");
}

#[test]
fn the_agent_gives_itself_a_task_only_after_a_yes() {
    for (answer, count) in [("os.permit", 1), ("os.deny", 0)] {
        let bad = send("desktop", "os.schedule", json!({ "prompt": "tidy up", "time": "8 am" }));
        let good = send("desktop", "os.schedule", daily("tidy up"));
        let (mut desk, seen) = desk(vec![vec![bad], vec![good], vec![reply("Every day at 8")]]);
        desk.ask("desktop", "tidy up every morning");
        desk.wait();
        let failed = last_result(&seen);
        assert!(!failed.ok && failed.output.to_string().contains("08:30"), "{failed:?}");
        let (id, _, action) = desk.question().unwrap();
        assert_eq!(action, "The agent wants to give itself a task");
        assert_eq!(desk.tasks(), []);
        desk.person("desktop", answer, json!({ "arg": id }));
        desk.wait();
        assert_eq!(desk.tasks().len(), count);
    }
}

#[test]
fn nobody_else_makes_a_task_without_a_question() {
    let mut desk = TestDesk::new();
    desk.open("one");
    for actor in [Actor::Agent("salmos".into()), Actor::Remote("ana".into()), Actor::System] {
        let direct = desk.send(actor, "desktop", "os.schedule", daily("spy"));
        assert!(direct.unwrap_err().to_string().contains("can't send"));
    }
    // A timer would send it later, when nobody looks.
    let msg_type = String::from("os.schedule");
    let later = Command::Schedule { delay_ms: 1, msg_type, payload: daily("spy") };
    desk.send(Actor::Remote("ana".into()), "one", "run", json!({ "commands": [later] })).unwrap();
    desk.now.set(desk.now.get() + 10);
    desk.os.tick();
    assert_eq!(desk.tasks(), []);
}

#[test]
fn the_history_remembers_what_the_agent_did_something_for() {
    let clear = || vec![send("pad", "body", json!({ "value": "new" }))];
    let again = || vec![send("pad", "body", json!({ "value": "newer" }))];
    let (mut desk, _) = desk(vec![clear(), vec![], again(), vec![]]);
    desk.person("pad", "body", json!({ "value": "old" }));
    desk.ask("pad", "Write something new\nand more");
    desk.wait();
    let plan = json!({ "prompt": "Write again", "repeat": "daily", "time": "08:00" });
    desk.person("desktop", "os.schedule", plan);
    desk.person("desktop", "os.run_scheduled", json!({ "id": 1 }));
    desk.wait();
    let why: Vec<_> = desk.os.system_info().changes.into_iter().map(|it| it.why).collect();
    let request = "because of the request “Write something new…”".to_string();
    let task = "because of your scheduled task “Write again”".to_string();
    assert_eq!(why, [None, Some(request), Some(task)]);
}
