use std::sync::mpsc::channel;

use os_core::{Actor, Message};

use super::super::Typed;
use super::*;

const LONG: Duration = Duration::from_secs(60);

fn typed(payload: Value) -> Typed {
    Typed::from_message(&Message::new(Actor::Human, "terminal", "os.type", payload)).unwrap()
}

/// Runs a command in a terminal of 40 columns and 5 rows. Whenever a line of the screen ends with
/// one of the texts, in their order, the person does what belongs to it.
fn run(command: &str, mut steps: Vec<(&'static str, Value)>) -> Value {
    let folder = tempfile::tempdir().unwrap();
    let shell = Shell::new();
    let handle = shell.handle();
    let (sender, screens) = channel::<Screen>();
    let person = thread::spawn(move || {
        steps.reverse();
        for screen in screens {
            let shows = |wanted: &str| screen.lines.iter().any(|line| line.text.ends_with(wanted));
            if let Some((_, payload)) = steps.pop_if(|(wanted, _)| shows(wanted)) {
                match payload["key"].as_str() {
                    Some("stop") => handle.stop(),
                    _ => handle.type_keys(typed(payload)),
                }
            }
        }
        assert!(steps.is_empty(), "never happened: {steps:?}");
    });
    let show = move |screen| drop(sender.send(screen));
    let result = shell.run_in_terminal(command, folder.path(), None, (40, 5), LONG, show).unwrap();
    person.join().unwrap();
    result
}

fn lines(result: &Value) -> Vec<&str> {
    result["lines"].as_array().unwrap().iter().map(|line| line["text"].as_str().unwrap()).collect()
}

#[test]
fn a_program_sees_a_real_terminal_of_the_right_size() {
    let result = run("test -t 0 && test -t 1 && stty size; echo $TERM; exit 3", vec![]);
    assert_eq!(lines(&result), ["5 40", "xterm-256color"]);
    assert_eq!((&result["code"], &result["stopped"]), (&json!(3), &json!(false)));
}

#[test]
fn a_program_can_ask_the_person() {
    let command = "printf 'Name:'; read name; echo \"Hello $name\"";
    let result = run(command, vec![("Name:", json!({ "text": "Ana\n" }))]);
    assert_eq!(lines(&result), ["Name:Ana", "Hello Ana"]);
}

#[test]
fn a_password_never_shows() {
    let command = "stty -echo; printf 'Password:'; read secret; stty echo; echo; echo ${#secret}";
    let result = run(command, vec![("Password:", json!({ "text": "hunter2\n" }))]);
    assert_eq!(lines(&result), ["Password:", "7"]);
}

#[test]
fn ctrl_c_goes_to_the_program_and_stop_ends_it() {
    let trap = "trap 'echo caught; exit 5' INT; echo ready; while :; do sleep 0.05; done";
    let result = run(trap, vec![("ready", json!({ "key": "ctrl+c" }))]);
    assert_eq!((lines(&result)[1], &result["code"]), ("^Ccaught", &json!(5)));

    let result = run("echo ready; sleep 60", vec![("ready", json!({ "key": "stop" }))]);
    assert_eq!((&result["code"], &result["stopped"]), (&json!(130), &json!(true)));
    let deaf = "trap '' INT; echo ready; while :; do sleep 60; done";
    let result = run(deaf, vec![("ready", json!({ "key": "stop" }))]);
    assert_eq!(result["code"], 130);
}

#[test]
fn a_program_hears_about_a_new_size() {
    let command = "echo ready; read _; stty size";
    let step = json!({ "key": "enter", "cols": 100, "rows": 30 });
    assert_eq!(lines(&run(command, vec![("ready", step)])).last().unwrap(), &"30 100");
}

#[test]
fn a_command_that_is_not_the_persons_has_a_limit() {
    let folder = tempfile::tempdir().unwrap();
    let limit = Duration::from_millis(300);
    let shell = Shell::new();
    let result = shell.run_in_terminal("sleep 60", folder.path(), None, (40, 5), limit, |_| {});
    assert_eq!(result.unwrap()["code"], 124);
}

#[test]
fn only_the_end_of_a_flood_is_kept() {
    let result = run("seq 1 100000", vec![]);
    let lines = lines(&result);
    assert!(lines.len() <= 505, "{}", lines.len());
    assert_eq!(lines.last().unwrap(), &"100000");
}

#[cfg(target_os = "linux")]
#[test]
fn lists_of_files_have_colors() {
    let result = run("mkdir docs; ls", vec![]);
    assert_eq!(result["lines"][0]["text"], "docs");
    assert!(result["lines"][0]["colors"][0]["text"].is_object(), "{result}");
}
