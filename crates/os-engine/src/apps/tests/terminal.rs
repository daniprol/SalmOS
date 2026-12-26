use os_core::ui::{LineStyle, TerminalLine};

use super::*;

const LONG: Duration = Duration::from_secs(20);

impl Desk {
    /// The lines of the terminal, each with a mark for its style.
    #[track_caller]
    fn lines(&mut self) -> Vec<String> {
        let marked = |line: &TerminalLine| {
            let mark = match line.style {
                LineStyle::Command => "",
                LineStyle::Output => "| ",
                LineStyle::Error => "! ",
                LineStyle::Dim => "- ",
            };
            format!("{mark}{}", line.text)
        };
        match self.window("terminal").children()[..] {
            [UiNode::Terminal { lines, .. }] => lines.iter().map(marked).collect(),
            ref other => panic!("not only a terminal: {other:?}"),
        }
    }

    /// The prompt, what is on the line, and whether a command runs.
    #[track_caller]
    fn line(&mut self) -> (String, bool) {
        match self.window("terminal").find("line") {
            Some(UiNode::Terminal { prompt, value, busy, .. }) => {
                (format!("{prompt} {value}"), *busy)
            }
            other => panic!("no terminal: {other:?}"),
        }
    }

    #[track_caller]
    fn press(&mut self, key: &'static str) {
        self.act("terminal", "line", Interaction::Key(key));
    }

    #[track_caller]
    fn enter(&mut self, command: &str) {
        self.act("terminal", "line", Interaction::Submit(command.into()));
    }

    fn error(&self) -> Option<String> {
        self.os.windows.get("terminal").unwrap().error.clone()
    }

    fn send_as(&mut self, actor: &Actor, msg_type: &str, payload: Value) {
        self.os.dispatch(Message::new(actor.clone(), "terminal", msg_type, payload)).unwrap();
    }
}

fn terminal(files: &[(&str, &str)]) -> Desk {
    let mut desk = desk(files);
    desk.open("terminal");
    desk
}

/// Everybody but the person at this computer.
fn others() -> [Actor; 2] {
    [Actor::Agent("claude".into()), Actor::Remote("ana".into())]
}

#[test]
fn it_looks_like_a_terminal() {
    let mut desk = terminal(&[]);
    assert_eq!(desk.lines(), ["- Type a command. Up brings back earlier ones."]);
    desk.write("terminal", "line", "echo h");
    assert_eq!(desk.line(), ("~ $ echo h".into(), false));
    desk.run("echo hi");
    desk.run("");
    assert_eq!(desk.lines()[1..], ["~ $ echo hi", "| hi", "~ $ "]);
    assert_eq!(desk.line(), ("~ $ ".into(), false));
}

#[test]
fn a_failure_is_told_once_and_goes_away_with_the_next_command() {
    let mut desk = terminal(&[]);
    desk.press("clear");
    let command = by_system("echo oops >&2; exit 3", "[Console]::Error.WriteLine('oops'); exit 3");
    desk.run(command);
    assert_eq!(desk.lines(), [&format!("~ $ {command}"), "| oops", "- failed with code 3"]);
    let error = desk.error().unwrap();
    assert_eq!(error, format!("`{command}` failed with code 3\noops"), "for the agent");
    assert_eq!(desk.model("terminal")["code"], 3);

    desk.enter("sleep 0");
    assert_eq!(desk.error(), None);
    assert!(desk.os.run_until_idle(LONG));
    assert_eq!(desk.model("terminal")["code"], 0);
}

#[test]
fn a_problem_that_the_app_does_not_know_about_gets_a_line() {
    let mut desk = terminal(&[]);
    desk.press("clear");
    desk.os.set_error("terminal", Some("The disk is full".into()));
    assert_eq!(desk.lines(), ["! The disk is full"]);
}

#[test]
fn a_running_command_has_no_prompt_and_the_next_one_waits_on_the_line() {
    let mut desk = terminal(&[]);
    desk.enter("sleep 0");
    assert!(desk.line().1);
    desk.enter("echo two");
    assert_eq!(desk.line(), ("~ $ echo two".into(), true));
    assert!(desk.os.run_until_idle(LONG));
    desk.run("echo two");
    assert_eq!(desk.lines()[1..], ["~ $ sleep 0", "~ $ echo two", "| two"]);
}

#[test]
fn ctrl_c_stops_the_command_or_drops_the_line() {
    let mut desk = terminal(&[]);
    desk.write("terminal", "line", "rm x");
    desk.press("stop");
    assert_eq!(desk.line().0, "~ $ ");

    desk.press("clear");
    desk.enter("echo a; sleep 60; echo b");
    desk.press("stop");
    assert!(desk.os.run_until_idle(LONG));
    assert_eq!(desk.lines().last().unwrap(), "- stopped");
    assert!(!desk.lines().contains(&"| b".into()));
    assert_eq!((desk.line().1, desk.error()), (false, None));
    assert_eq!(desk.model("terminal")["code"], 130);
    desk.run("echo again");
    assert_eq!(desk.lines().last().unwrap(), "| again");
}

#[test]
fn an_agent_cannot_stop_a_command_and_its_code_has_to_ask() {
    let mut desk = terminal(&[]);
    desk.enter("sleep 60");
    desk.send_as(&others()[0], "line", json!({ "key": "stop" }));
    assert!(desk.line().1);
    desk.press("stop");
    assert!(desk.os.run_until_idle(LONG));

    let patch = "function update(m, msg) end";
    desk.os.patch_app(others()[0].clone(), "terminal", patch).unwrap();
    desk.enter("sleep 60");
    desk.answer("os.permit");
    desk.press("stop");
    desk.answer("os.deny");
    assert!(desk.line().1, "it still runs");
    desk.press("stop");
    desk.answer("os.permit");
    assert!(desk.os.run_until_idle(LONG));
    assert_eq!(desk.model("terminal")["code"], 130);
}

#[test]
fn up_brings_back_earlier_commands_and_clear_empties_the_screen() {
    let mut desk = terminal(&[]);
    desk.run("echo one");
    desk.run("echo two");
    desk.press("up");
    desk.press("up");
    assert_eq!(desk.line().0, "~ $ echo one");
    desk.press("down");
    assert_eq!(desk.line().0, "~ $ echo two");
    desk.press("clear");
    assert_eq!((desk.lines().len(), desk.line().0), (0, "~ $ echo two".into()));
    desk.run("sleep 0; exit 1");
    desk.run("clear");
    assert_eq!((desk.lines().len(), desk.error()), (0, None));
}

#[test]
fn several_lines_run_as_one_command() {
    let mut desk = terminal(&[]);
    desk.press("clear");
    desk.write("terminal", "line", "echo a\necho b");
    assert_eq!(desk.lines().len(), 0, "nothing runs before Enter");
    desk.run("echo a\necho b");
    assert_eq!(desk.lines(), ["~ $ echo a\necho b", "| a", "| b"]);
}

#[test]
fn cd_stays_inside_the_workspace() {
    let mut desk = terminal(&[("it's here/a.txt", "a")]);
    desk.run("cd \"it's here\"");
    let list = by_system("ls", "(ls).Name");
    desk.run(list);
    assert_eq!(desk.lines()[2..], [&format!("~/it's here $ {list}"), "| a.txt"]);
    for refused in ["cd ../..", "cd /etc", "cd missing"] {
        desk.run(refused);
        assert_eq!(desk.model("terminal")["folder"], "it's here");
        assert!(desk.lines().last().unwrap().starts_with("! "), "{refused}");
        assert!(desk.error().unwrap().contains(refused));
    }
    desk.run("cd");
    assert_eq!(desk.error(), None);
    assert_eq!(desk.line().0, "~ $ ");
    // Nobody else can put the person somewhere.
    for other in others() {
        desk.send_as(&other, "dir_listed", json!({ "path": "it's here" }));
        assert_eq!(desk.line().0, "~ $ ");
    }
}

#[test]
fn an_agent_needs_permission_and_leaves_the_line_alone() {
    let mut desk = terminal(&[]);
    desk.write("terminal", "line", "my wor");
    desk.send_as(&others()[0], "run", json!({ "value": "touch made" }));
    desk.answer("os.deny");
    assert_eq!(desk.line(), ("~ $ my wor".into(), false));
    assert_eq!(desk.file("made"), None);
    assert_eq!(desk.error(), None);
    assert!(desk.lines().last().unwrap().contains("the person said no"));
}

#[test]
fn enter_is_no_consent_to_the_words_of_others() {
    let mut desk = terminal(&[]);
    desk.run("echo mine");
    for other in others() {
        desk.send_as(&other, "line", json!({ "value": "touch made" }));
        desk.enter("touch made");
        desk.answer("os.deny");
        desk.send_as(&other, "run", json!({ "value": "touch made" }));
        assert!(desk.os.desktop().questions.is_empty(), "after a no it can't ask again");

        desk.send_as(&other, "line", json!({ "value": "touch " }));
        desk.enter("touch made");
        desk.answer("os.deny");

        desk.send_as(&other, "line", json!({ "key": "up" }));
        desk.enter("echo mine");
        desk.answer("os.deny");
        assert_eq!(desk.model("terminal")["recent"], json!(["echo mine"]));
    }
    assert_eq!(desk.file("made"), None);
    desk.press("up");
    desk.enter("echo mine");
    assert!(desk.os.desktop().questions.is_empty(), "these are the person's own words");
}

#[test]
fn undo_is_about_the_desktop_and_never_about_the_terminal() {
    let mut desk = terminal(&[]);
    desk.open("todo");
    desk.write("todo", "draft", "milk");
    desk.run("echo hi");
    let lines = desk.lines();
    desk.os("os.undo", json!({}));
    assert_eq!(desk.model("todo")["draft"], "");
    assert_eq!(desk.lines(), lines);

    desk.os("os.redo", json!({}));
    desk.os.dispatch(Message::new(Actor::Human, "terminal", "os.close", json!({}))).unwrap();
    desk.os("os.undo", json!({}));
    assert_eq!(desk.lines(), lines, "a closed terminal comes back with its output");
}

#[test]
fn exit_closes_the_window_and_the_end_of_a_command_does_not() {
    for exit in ["exit", " exit 3 "] {
        let mut desk = terminal(&[]);
        for stays in ["sleep 0", "sleep 0; exit 1", "echo exit"] {
            desk.run(stays);
            assert!(desk.os.windows.get("terminal").is_some(), "{stays}");
        }
        desk.run(exit);
        assert!(desk.os.windows.get("terminal").is_none(), "{exit}");
        desk.os("os.undo", json!({}));
        assert_eq!(desk.line(), ("~ $ ".into(), false), "Undo brings it back, ready to go on");
    }
}

#[test]
fn an_agent_cannot_close_the_terminal_with_exit() {
    let mut desk = terminal(&[]);
    desk.send_as(&others()[0], "run", json!({ "value": "exit" }));
    assert_eq!(desk.line(), ("~ $ ".into(), false));
    assert!(desk.error().unwrap().contains("ask them to close it"));
}
