//! Whose commands are confined, and what the person hears about it. Whether a confined command can get
//! out is tested in `effects/confine/tests.rs`.

use os_core::{Actor, ShellMode};

use super::*;
use crate::effects::test_shell::writes;

/// Copies a file from outside of the workspace.
const LOOK_OUTSIDE: &str = "cat ../secret > seen";

/// A desk with a secret next to the workspace. `None` on a computer that can't confine anything. On
/// Linux that is a failure where our checks run.
fn desk_with_secret(answers: Vec<Vec<ToolCall>>) -> Option<TestDesk> {
    let (mut desk, _) = desk(answers);
    if !desk.os.confines {
        let must = cfg!(target_os = "linux") && std::env::var_os("CI").is_some();
        assert!(!must, "this computer can't confine commands");
        eprintln!("SKIPPED: this computer can't confine commands");
        return None;
    }
    desk.open("one");
    std::fs::write(desk.folder.path().join("secret"), "secret").unwrap();
    Some(desk)
}

fn look_outside(ask_first: bool, network: bool) -> Command {
    let (command, mode) = (LOOK_OUTSIDE.into(), ShellMode::Quick);
    Command::RunShell { command, ask_first, network, mode }
}

impl TestDesk {
    /// What the question says besides the command.
    fn because(&mut self) -> String {
        match self.os.desktop().questions.remove(0) {
            UiNode::Permission { because, .. } => because,
            other => panic!("{other:?}"),
        }
    }

    fn says_yes(&mut self) {
        let (id, ..) = self.question().unwrap();
        self.person("desktop", "os.permit", json!({ "arg": id }));
        self.wait();
    }

    /// Whether the command has read the secret. Fails when it did not run at all.
    fn got_out(&self) -> bool {
        self.read("seen").unwrap() == "secret"
    }
}

#[test]
fn a_command_of_the_agent_is_confined_in_every_mode() {
    for mode in ["ask", "auto", "yolo"] {
        let steps = vec![vec![shell(LOOK_OUTSIDE)], vec![]];
        let Some(mut desk) = desk_with_secret(steps) else { return };
        desk.set_mode("pad", mode);
        desk.ask("pad", "go");
        desk.wait();
        if mode != "yolo" {
            let words = "The command is confined to your SalmOS folder and has no network.";
            assert_eq!(desk.because(), words);
            desk.says_yes();
        }
        assert!(!desk.got_out(), "{mode}");
    }
}

#[test]
fn only_what_the_person_does_themselves_is_free() {
    let Some(mut desk) = desk_with_secret(Vec::new()) else { return };
    desk.run("one", look_outside(false, false));
    desk.wait();
    assert!(desk.got_out(), "their own command");

    // Somebody else wrote it, and a yes doesn't make it theirs.
    desk.run("one", look_outside(true, false));
    desk.says_yes();
    assert!(!desk.got_out(), "a line of somebody else");

    let run = json!({ "commands": [look_outside(false, false)] });
    for actor in [Actor::Remote("ana".into()), Actor::Agent("hint".into())] {
        desk.write("seen", "secret");
        desk.send(actor.clone(), "one", "run", run.clone()).unwrap();
        desk.says_yes();
        assert!(!desk.got_out(), "{actor}");
    }

    desk.write("seen", "secret");
    let button = r#"{ "type": "text", "content": "new" }"#;
    desk.os.patch_app(crate::history::Author::run("x"), "one", button).unwrap();
    desk.run("one", look_outside(false, false));
    desk.says_yes();
    assert!(!desk.got_out(), "a click in code that an agent changed");
}

#[test]
fn the_question_says_when_a_command_can_use_the_network() {
    let Some(mut desk) = desk_with_secret(Vec::new()) else { return };
    desk.run("one", look_outside(true, true));
    let words = "The command is confined to your SalmOS folder, but it can use the network.";
    assert_eq!(desk.because(), words);
}

#[test]
fn a_computer_that_can_not_confine_commands_says_so() {
    let (mut desk, _) = desk(vec![vec![shell(&writes("x", "a"))], vec![]]);
    desk.os.confines = false;
    desk.ask("pad", "go");
    desk.wait();
    assert!(desk.because().starts_with("This computer can't confine the command."));
    assert!(!desk.os.desktop().agent.confined);
    desk.says_yes();
    assert!(desk.read("a").is_some());
}
