//! The same promises as in the tests for Unix, with PowerShell.

use std::path::Path;
use std::sync::mpsc::channel;
use std::thread;
use std::time::{Duration, Instant};

use os_core::{Actor, Message};
use serde_json::{Value, json};

use super::super::{Screen, Shell, Typed};
use super::*;

const LONG: Duration = Duration::from_secs(60);

fn run(command: &str, folder: &Path) -> Value {
    Shell::new().run(command, folder, LONG).unwrap()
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
    let result = shell.run_in_terminal(command, folder.path(), (60, 10), LONG, show).unwrap();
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
    assert_eq!(result["stdout"], "größer €\r\n", "{result}");
    assert_eq!(result["stderr"], "err\r\n", "{result}");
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

#[test]
fn a_command_does_not_see_the_environment_of_the_os() {
    assert!(env::var_os("CARGO_MANIFEST_DIR").is_some(), "cargo sets this for tests");
    let folder = tempfile::tempdir().unwrap();
    let result = run("(Get-ChildItem env:).Name", folder.path());
    let names = result["stdout"].as_str().unwrap();
    assert!(names.contains("SystemRoot"), "{names}");
    for name in names.lines() {
        let is_known = ENVIRONMENT.iter().any(|known| known.eq_ignore_ascii_case(name));
        // PowerShell sets this one.
        assert!(is_known || name == "PSExecutionPolicyPreference", "{name}");
    }
}

#[test]
fn a_slow_command_is_stopped_with_everything_it_started() {
    let folder = tempfile::tempdir().unwrap();
    let started = Instant::now();
    // The inner program holds the output open, so this ends only when that one is gone too.
    let command = "echo started; cmd /c ping -n 60 127.0.0.1";
    let result = Shell::new().run(command, folder.path(), Duration::from_secs(5)).unwrap();
    assert!(started.elapsed() < Duration::from_secs(30));
    assert!(result["stdout"].as_str().unwrap().starts_with("started"), "{result}");
    assert_eq!(result["code"], 124);
    // A folder that a program is in can't be removed.
    folder.close().unwrap();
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
