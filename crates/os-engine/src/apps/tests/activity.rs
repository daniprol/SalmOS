//! The activity monitor, with a computer that is always equally busy.

use super::*;
use crate::harness::MockBrain;
use os_core::ToolCall;

#[test]
fn it_measures_only_while_somebody_looks() {
    let mut desk = desk(&[]);
    desk.pause(2000);
    assert!(desk.os.system_info().readings.is_empty());
    desk.open("activity");
    desk.pause(2000);
    let text = desk.text("activity");
    for words in ["42 %", "8 cores", "6.1 GB", "of 16.0 GB", "Nothing is running"] {
        assert!(text.contains(words), "no `{words}` in {text}");
    }
    let total = "SalmOS uses 14 % of the processor and 1.5 GB";
    for words in ["3.2 %", "212 MB", "11 %", "1.3 GB", total] {
        assert!(text.contains(words), "no `{words}` in {text}");
    }
    assert!(!text.contains("Commands and other programs"), "none is running");
    for _ in 0..100 {
        desk.pause(2000);
    }
    assert_eq!(desk.os.system_info().readings.len(), 60);
    desk.pause(1000);
    let before = desk.os.version();
    desk.pause(100);
    assert_eq!(desk.os.version(), before, "nothing to draw between two readings");

    let minimize = Message::new(Actor::Human, "activity", "os.minimize", json!({}));
    desk.os.dispatch(minimize).unwrap();
    let before = desk.os.version();
    desk.pause(10_000);
    assert_eq!(desk.os.version(), before);
}

#[test]
fn a_command_and_the_agent_can_be_stopped() {
    let answers = vec![vec![ToolCall::RunCommand { command: "echo hi".into(), network: false }]];
    let mut desk = desk_with(&[], Some(Box::new(MockBrain::new(answers))));
    desk.open("terminal");
    desk.act("terminal", "line", Interaction::Submit("sleep 20".into()));
    desk.open("activity");
    desk.pause(65_000);
    assert_eq!(desk.items("activity", "pick"), ["sleep 20"]);
    assert!(desk.text("activity").contains("1 min 5 s"));
    desk.act("activity", "pick", Interaction::Pick(0));
    desk.click("activity", "stop");
    assert!(desk.os.run_until_idle(Duration::from_secs(20)));
    assert!(desk.items("activity", "pick").is_empty());

    desk.click("activity", "pause");
    desk.os("os.ask", json!({ "prompt": "say hi" }));
    assert!(desk.text("activity").contains("waits until you go on"));
    desk.click("activity", "pause");
    desk.act("activity", "pick", Interaction::Pick(0));
    desk.click("activity", "stop");
    assert!(desk.text("activity").contains("The agent has nothing to do"));
}
