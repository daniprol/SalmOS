//! The app for scheduled tasks, used through its widgets.

use os_core::{ScheduledTask, ToolCall};

use super::*;
use crate::harness::MockBrain;

impl Desk {
    fn tasks(&self) -> Vec<ScheduledTask> {
        self.os.system_info().schedule
    }

    #[track_caller]
    fn sees(&mut self, words: &str) {
        let text = self.text("schedule");
        assert!(text.contains(words), "no `{words}` in {text}");
    }

    fn add_task(&mut self, prompt: &str) {
        self.click("schedule", "new");
        self.write("schedule", "prompt", prompt);
        self.click("schedule", "add");
    }
}

#[test]
fn a_task_is_added_started_and_deleted() {
    let answers = vec![vec![ToolCall::Reply { text: "All tidy".into() }]];
    let mut desk = desk_with(&[], Some(Box::new(MockBrain::new(answers))));
    desk.open("schedule");
    desk.click("schedule", "new");
    let Some(UiNode::Button { disabled: true, .. }) = desk.window("schedule").find("add").cloned()
    else {
        panic!("an empty task can be added")
    };
    desk.write("schedule", "prompt", "Tidy up");
    desk.choose("schedule", "repeat", "Every week");
    desk.choose("schedule", "day", "Friday");
    desk.write("schedule", "time", "9:3x");
    desk.sees("Write the time as 08:30");
    desk.write("schedule", "time", "9:30");
    desk.click("schedule", "add");
    assert_eq!(desk.tasks()[0].plan.when(), "Every Friday at 09:30");
    desk.sees("Every Friday");
    desk.sees("1 task");

    desk.click("schedule", "run");
    assert!(desk.os.run_until_idle(Duration::from_secs(20)));
    desk.sees("All tidy");
    desk.act("schedule", "switch", Interaction::Toggle(false));
    desk.sees("Off");

    desk.click("schedule", "delete");
    desk.sees("once more");
    assert_eq!(desk.tasks().len(), 1, "the first click only asks");
    desk.click("schedule", "delete");
    assert_eq!(desk.tasks(), []);
}

#[test]
fn changes_save_themselves_after_a_pause() {
    let mut desk = desk(&[]);
    desk.open("schedule");
    desk.add_task("Tidy up");
    desk.add_task("Water the plants");
    desk.sees("Water the plants");
    desk.write("schedule", "prompt", "Water all plants");
    assert_eq!(desk.tasks()[1].plan.prompt, "Water the plants");
    desk.pause(1000);
    assert_eq!(desk.tasks()[1].plan.prompt, "Water all plants");

    desk.write("schedule", "time", "9:");
    desk.pause(1000);
    assert_eq!(desk.tasks()[1].plan.time, "08:00", "half a time is not saved");
    desk.write("schedule", "time", "9:15");
    desk.act("schedule", "pick", Interaction::Pick(0));
    assert_eq!(desk.tasks()[1].plan.time, "9:15", "the next task doesn't lose it");
    assert_eq!(desk.tasks()[0].plan.prompt, "Tidy up");
}

#[test]
fn a_patched_window_asks_before_it_makes_a_task() {
    let mut desk = desk(&[]);
    desk.open("schedule");
    let patch = "local old = view function view(m, default) return old(m, default) end";
    desk.os.patch_app(crate::harness::agent(), "schedule", patch).unwrap();
    desk.add_task("Tidy up");
    assert_eq!(desk.tasks(), []);
    let Some(UiNode::Permission { detail, .. }) = desk.os.desktop().questions.into_iter().next()
    else {
        panic!("no question")
    };
    assert!(detail.contains("Every day at 08:00: Tidy up"), "{detail}");
}
