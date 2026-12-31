//! The app Agents with a real run.

use super::*;
use crate::harness::MockBrain;
use os_core::ToolCall;
use os_core::agent::FsOp;

#[test]
fn a_request_and_its_steps_show_and_can_be_undone() {
    let write = ToolCall::FsOps {
        op: FsOp::Write,
        path: "a.txt".into(),
        content: "hi".into(),
        old: String::new(),
        lines: None,
        to: String::new(),
        words: String::new(),
        page: None,
    };
    let answers = vec![vec![write, ToolCall::Reply { text: "It is there.".into() }]];
    let mut desk = desk_with(&[], Some(Box::new(MockBrain::new(answers))));
    assert!(desk.os.system_info().runs.is_empty(), "nobody looks at them");
    desk.open("agents");
    desk.os("os.ask", json!({ "prompt": "make a file" }));
    assert!(desk.os.run_until_idle(Duration::from_secs(20)));
    for words in ["make a file", "Wrote a.txt", "It is there.", "No agent is working"] {
        assert!(desk.text("agents").contains(words), "no `{words}`");
    }
    assert_eq!(desk.file("a.txt").as_deref(), Some("hi"));
    desk.click("agents", "undo");
    assert_eq!(desk.file("a.txt"), None);
}

#[test]
fn the_time_goes_on_only_while_an_agent_works() {
    let answers = vec![vec![ToolCall::RunCommand { command: "echo hi".into(), network: false }]];
    let mut desk = desk_with(&[], Some(Box::new(MockBrain::new(answers))));
    desk.open("agents");
    let is_drawn_again = |desk: &mut Desk| {
        let before = desk.os.version();
        desk.pause(1000);
        desk.os.version() != before
    };
    assert!(!is_drawn_again(&mut desk));
    desk.os("os.ask", json!({ "prompt": "say hi" }));
    desk.pause(100); // until the question about the command
    assert!(is_drawn_again(&mut desk));
    desk.click("agents", "stop");
    is_drawn_again(&mut desk);
    assert!(!is_drawn_again(&mut desk));
}
