//! The same promises as in the tests for Unix, with PowerShell.

use std::path::Path;
use std::sync::mpsc::channel;
use std::thread;
use std::time::{Duration, Instant};

use os_core::{Actor, Message};
use serde_json::{Value, json};

use super::super::{Screen, Shell, Typed};
use super::*;
use crate::effects::test_shell::{Sleeper, wait_for_the_end};

const LONG: Duration = Duration::from_secs(60);

fn run(command: &str, folder: &Path) -> Value {
    Shell::new().run(command, folder, None, LONG).unwrap()
}

/// Runs a command in a terminal of 60 columns and 10 rows. When a line of the screen ends with
/// `wanted`, the person types something, or stops the command.
fn run_in_terminal(command: &str, wanted: &'static str, answer: Value) -> Value {
    let folder = tempfile::tempdir().unwrap();
    let shell = Shell::new();
    let handle = shell.handle();
    let (sender, screens) = channel::<Screen>();
    let person = thread::spawn(move || {
        let mut has_answered = answer.is_null();
        for screen in screens {
            let is_there = screen.lines.iter().any(|line| line.text.trim_end().ends_with(wanted));
            if !has_answered && is_there {
                has_answered = true;
                match answer["key"].as_str() {
                    Some("stop") => handle.stop(),
                    _ => {
                        let typed = Message::new(Actor::Human, "t", "os.type", answer.clone());
                        handle.type_keys(Typed::from_message(&typed).unwrap());
                    }
                }
            }
        }
        assert!(has_answered, "it never showed {wanted}");
    });
    let show = move |screen| drop(sender.send(screen));
    let result = shell.run_in_terminal(command, folder.path(), None, (60, 10), LONG, show).unwrap();
    person.join().unwrap();
    result
}

fn text(result: &Value) -> String {
    let lines = result["lines"].as_array().unwrap().iter();
    lines.map(|line| line["text"].as_str().unwrap().trim_end()).collect::<Vec<_>>().join("\n")
}

#[test]
fn a_command_returns_its_output_and_code() {
    let folder = tempfile::tempdir().unwrap();
    let result = run("echo 'größer €'; [Console]::Error.WriteLine('err'); exit 3", folder.path());
    assert_eq!(result["stdout"], "größer €\n", "{result}");
    assert_eq!(result["stderr"], "err\n", "{result}");
    assert_eq!(result["code"], 3);
}

#[test]
fn the_code_says_whether_it_worked() {
    let folder = tempfile::tempdir().unwrap();
    for (command, expected) in [
        ("echo a", 0),
        ("cmd /c exit 7", 7),
        ("cmd /c exit 7; echo a", 0),
        ("Get-Item missing", 1),
        ("echo \"a b\" # a comment", 0),
        ("if (", 1),
    ] {
        let result = run(command, folder.path());
        assert_eq!(result["code"], expected, "{command}: {result}");
    }
}

/// The keys of the person are among what must stay outside. Cargo's own variables stand for them.
#[test]
fn a_command_does_not_see_the_environment_of_the_os() {
    assert!(env::var_os("CARGO_MANIFEST_DIR").is_some(), "cargo sets this for tests");
    let folder = tempfile::tempdir().unwrap();
    let command = "(Get-ChildItem env:).Name";
    let without_terminal = run(command, folder.path())["stdout"].as_str().unwrap().to_string();
    let in_terminal = text(&run_in_terminal(command, "", Value::Null));
    for names in [without_terminal, in_terminal] {
        assert!(names.contains("SystemRoot"), "{names}");
        for name in names.lines() {
            let is_known = ENVIRONMENT.iter().any(|known| known.eq_ignore_ascii_case(name));
            // PowerShell sets this one.
            assert!(is_known || name == "PSExecutionPolicyPreference", "{name}");
        }
    }
}

#[test]
fn files_of_a_command_can_be_read_everywhere() {
    let folder = tempfile::tempdir().unwrap();
    run("echo 'größer €' > a.txt; echo é | Set-Content b.txt; cat a.txt", folder.path());
    for (name, expected) in [("a.txt", "größer €"), ("b.txt", "é")] {
        let text = std::fs::read_to_string(folder.path().join(name)).unwrap();
        assert_eq!(text.trim_start_matches('\u{feff}').trim_end(), expected);
    }
}

#[test]
fn a_slow_command_ends_with_everything_it_started() {
    let folder = tempfile::tempdir().unwrap();
    let sleeper = Sleeper::new(folder.path());
    let limit = Duration::from_secs(10);
    let result = Shell::new().run(&sleeper.command, folder.path(), None, limit).unwrap();
    assert_eq!((&result["stdout"], &result["code"]), (&json!("ready\n"), &json!(124)));
    wait_for_the_end(sleeper.connect());
}

#[test]
fn a_stopped_command_ends_with_everything_it_started() {
    let folder = tempfile::tempdir().unwrap();
    let sleeper = Sleeper::new(folder.path());
    let (shell, command) = (Shell::new(), sleeper.command.clone());
    let stopper = shell.handle();
    let person = thread::spawn(move || {
        let connection = sleeper.connect();
        stopper.stop();
        wait_for_the_end(connection);
    });
    let result = shell.run(&command, folder.path(), None, LONG).unwrap();
    person.join().unwrap();
    assert_eq!((&result["code"], &result["stopped"]), (&json!(130), &json!(true)));
}

#[test]
fn a_program_can_ask_the_person() {
    let command = "$name = Read-Host 'Name'; echo \"Hello $name\"";
    let result = run_in_terminal(command, "Name:", json!({ "text": "Ana\n" }));
    assert_eq!(text(&result), "Name: Ana\nHello Ana", "{result}");
    assert_eq!((&result["code"], &result["stopped"]), (&json!(0), &json!(false)));
}

#[test]
fn a_terminal_has_colors_a_size_and_a_code() {
    let command = "Write-Host red -ForegroundColor Red; [Console]::WindowWidth; exit 3";
    let result = run_in_terminal(command, "", Value::Null);
    assert_eq!(text(&result), "red\n60", "{result}");
    assert!(result["lines"][0]["colors"][0]["text"].is_object(), "{result}");
    assert_eq!(result["code"], 3);
}

#[test]
fn stop_ends_a_program_in_a_terminal() {
    let command = "echo ready; ping -n 60 127.0.0.1 > $null; Start-Sleep 60";
    let started = Instant::now();
    let result = run_in_terminal(command, "ready", json!({ "key": "stop" }));
    assert!(started.elapsed() < Duration::from_secs(30));
    assert_eq!((&result["code"], &result["stopped"]), (&json!(130), &json!(true)));
}

#[test]
fn a_program_hears_about_a_new_size() {
    let command = "echo ready; while ([Console]::WindowWidth -eq 60) { Start-Sleep -m 20 }
        [Console]::WindowWidth";
    let result = run_in_terminal(command, "ready", json!({ "text": "", "cols": 100, "rows": 30 }));
    assert!(text(&result).ends_with("100"), "{result}");
}
