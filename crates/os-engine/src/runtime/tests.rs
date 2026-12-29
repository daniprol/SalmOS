use std::time::Duration;

use os_core::{Actor, Command, OsError, ShellMode};
use serde_json::json;

use super::test_app::{ALL, SharedStore, TestDesk};

mod consent;
mod devices;
mod guests;
mod limits;
mod private;
mod settings;
mod sharing;
mod shortcuts;
mod sizes;
mod undo;

const LONG: Duration = Duration::from_secs(20);
const BUTTON: &str = r#"{ "type": "button", "id": "add", "label": "More" }"#;

fn claude() -> Actor {
    Actor::Agent("claude".into())
}

fn delete(path: &str) -> Command {
    Command::DeletePath { path: path.into() }
}

fn shell(command: &str) -> Command {
    Command::RunShell {
        command: command.into(),
        ask_first: false,
        network: false,
        mode: ShellMode::Quick,
    }
}

fn write(path: &str, content: &str) -> Command {
    Command::WriteFile { path: path.into(), content: content.into() }
}

/// The source of an app that an agent wrote. `body` is a part of its `update`, which goes on with
/// the model `m` and the message `msg`. `m.n` starts at 0.
fn agent_app(capabilities: &str, body: &str) -> String {
    format!(
        "app = {{
           title = 'Clock',
           capabilities = {{ {capabilities} }},
           messages = {{ 'files_changed', 'go', 'tick' }},
         }}
         function init() return {{ n = 0 }} end
         function update(m, msg)
           do {body} end
           return m
         end
         function view(m) return Window('Clock', {{ Text(m.n), Button {{ id = 'go', label = 'Go' }} }}) end"
    )
}

#[test]
fn the_window_that_travels_stays_in_front() {
    let mut desk = TestDesk::new();
    desk.open("one");
    desk.open("two");
    desk.person("one", "os.close", json!({}));
    desk.person("two", "os.travel", json!({ "position": 0 }));
    let desktop = desk.os.desktop();
    assert_eq!((desktop.windows.len(), desktop.focused.as_deref()), (2, Some("two")));
}

#[test]
fn undo_redo_and_travel_move_an_app_through_time() {
    let mut desk = TestDesk::new();
    desk.open("one");
    for _ in 0..3 {
        desk.person("one", "add", json!({}));
    }
    desk.person("desktop", "os.undo", json!({}));
    assert_eq!(desk.model("one")["count"], 2);
    desk.person("desktop", "os.redo", json!({}));
    assert_eq!(desk.model("one")["count"], 3);
    desk.person("desktop", "os.travel", json!({ "position": 0 }));
    assert_eq!(desk.model("one")["count"], 0);
    desk.person("desktop", "os.travel", json!({ "arg": "2" }));
    assert_eq!(desk.model("one")["count"], 2);

    desk.person("one", "type", json!({ "value": "new" }));
    let redo = desk.send(Actor::Human, "desktop", "os.redo", json!({}));
    assert!(redo.is_err(), "a new change ends the undone future");
}

#[test]
fn typing_is_undone_at_once() {
    let mut desk = TestDesk::new();
    desk.open("one");
    for text in ["h", "he", "hey"] {
        desk.person("one", "type", json!({ "value": text }));
        desk.now.set(desk.now.get() + 200);
    }
    desk.person("desktop", "os.undo", json!({}));
    assert_eq!(desk.model("one")["text"], "");
    desk.person("desktop", "os.redo", json!({}));
    assert_eq!(desk.model("one")["text"], "hey");
}

#[test]
fn a_person_runs_shell_commands_freely_until_an_agent_patches_the_app() {
    let mut desk = TestDesk::new();
    desk.open("one");
    desk.run("one", shell("echo hi"));
    assert!(desk.os.run_until_idle(LONG));
    let (name, payload) = desk.result("one");
    assert_eq!((name.as_str(), &payload["stdout"]), ("shell_done", &json!("hi\n")));

    desk.os.patch_app(claude(), "one", BUTTON).unwrap();
    desk.run("one", shell("echo hi"));
    let (id, actor, _) = desk.question().unwrap();
    assert_eq!(actor, "agent:one", "the patched code asks, not the person");

    desk.person("desktop", "os.deny", json!({ "arg": id }));
    assert_eq!(desk.result("one").0, "effect_failed");
    desk.person("desktop", "os.undo", json!({}));
    desk.person("desktop", "os.undo", json!({}));
    desk.run("one", shell("echo hi"));
    assert_eq!(desk.question(), None, "the original code is back");
}

#[test]
fn patched_code_cannot_borrow_a_click_through_another_window() {
    let mut desk = TestDesk::new();
    desk.open("one");
    desk.open("two");
    desk.os.patch_app(claude(), "one", BUTTON).unwrap();
    let payload = json!({ "commands": [shell("echo hi")] });
    let send = |msg_type: &str| Command::Send {
        window_id: Some("two".into()),
        msg_type: msg_type.into(),
        payload: payload.clone(),
    };
    desk.run("one", send("run"));
    assert_eq!(desk.question().unwrap().1, "agent:one");
}

#[test]
fn only_the_person_can_answer_an_agent() {
    let mut desk = TestDesk::new();
    desk.write("a.txt", "keep me");
    let ticket = desk.os.request(claude(), "desktop", delete("a.txt"), &ALL).unwrap();
    assert!(desk.os.take_results().is_empty(), "nothing happens before the answer");

    let (id, actor, action) = desk.question().unwrap();
    assert_eq!(
        (actor.as_str(), action.as_str()),
        ("agent:claude", "The agent claude wants to delete a.txt")
    );
    for actor in [claude(), Actor::System, Actor::Remote("dani".into())] {
        let answer = desk.send(actor, "desktop", "os.permit", json!({ "arg": id }));
        assert!(matches!(answer, Err(OsError::Denied(_))));
    }
    let wrong = desk.send(Actor::Human, "desktop", "os.permit", json!({ "arg": "99" }));
    assert!(wrong.is_err());
    assert!(desk.read("a.txt").is_some());

    desk.person("desktop", "os.permit", json!({ "arg": id }));
    assert_eq!(desk.read("a.txt"), None);
    assert_eq!(desk.question(), None);
    let results = desk.os.take_results();
    assert!(results.len() == 1 && results[0].0 == ticket && results[0].1.ok);
}

#[test]
fn a_refused_agent_hears_about_it() {
    let mut desk = TestDesk::new();
    desk.write("a.txt", "keep me");
    let ticket = desk.os.request(claude(), "desktop", delete("a.txt"), &ALL).unwrap();
    let id = desk.question().unwrap().0;
    desk.person("desktop", "os.deny", json!({ "arg": id }));
    let results = desk.os.take_results();
    assert!(results[0].0 == ticket && !results[0].1.ok);
    assert_eq!(desk.read("a.txt").unwrap(), "keep me");

    desk.os.request(claude(), "desktop", delete("missing.txt"), &ALL).unwrap();
    assert_eq!(desk.question(), None, "a pointless question is not asked");
    assert!(!desk.os.take_results()[0].1.ok);
}

#[test]
fn a_result_does_not_carry_the_rights_of_a_person() {
    let mut desk = TestDesk::new();
    desk.open("one");
    desk.write("a.txt", "text");
    let run = json!({ "commands": [shell("echo hi")] });
    desk.send(Actor::System, "one", "run", run).unwrap();
    assert!(desk.question().is_some());
}

#[test]
fn undo_brings_files_back() {
    let mut desk = TestDesk::new();
    desk.open("one");
    desk.run("one", write("a.txt", "first"));
    assert_eq!(desk.result("one").0, "file_written");
    desk.run("one", write("a.txt", "second"));
    desk.run("one", delete("a.txt"));
    assert_eq!(desk.result("one"), ("path_deleted".into(), json!({ "path": "a.txt" })));
    assert_eq!(desk.read("a.txt"), None);

    for expected in [Some("second"), Some("first"), None] {
        desk.person("desktop", "os.undo", json!({}));
        assert_eq!(desk.read("a.txt").as_deref(), expected);
    }
    for expected in [Some("first"), Some("second"), None] {
        desk.person("desktop", "os.redo", json!({}));
        assert_eq!(desk.read("a.txt").as_deref(), expected);
    }
    assert_eq!(desk.question(), None, "undo and redo never ask again");
}

#[test]
fn one_undo_takes_back_everything_that_one_click_did() {
    let mut desk = TestDesk::new();
    desk.open("one");
    desk.write("a.txt", "from the file");
    desk.person("one", "type", json!({ "value": "my words" }));
    desk.run("one", Command::ReadFile { path: "a.txt".into(), lines: None });
    assert_eq!(desk.result("one").0, "file_read");

    desk.person("desktop", "os.undo", json!({}));
    assert_eq!(desk.result("one").0, "", "the loaded file is gone");
    assert_eq!(desk.model("one")["text"], "my words", "and the text from before is not");
}

#[test]
fn results_come_back_as_documented() {
    let mut desk = TestDesk::new();
    desk.open("one");
    desk.write("a.txt", "text");
    desk.run("one", Command::ReadFile { path: "a.txt".into(), lines: None });
    let expected = json!({ "path": "a.txt", "content": "text" });
    assert_eq!(desk.result("one"), ("file_read".into(), expected));

    desk.run("one", Command::ListDir { path: ".".into() });
    let (name, listing) = desk.result("one");
    let changed = &listing["entries"][0]["changed"];
    assert!(changed.is_string());
    let entries = json!([{ "name": "a.txt", "is_dir": false, "size": 4, "changed": changed }]);
    assert_eq!(
        (name.as_str(), &listing),
        ("dir_listed", &json!({ "path": ".", "entries": entries }))
    );

    desk.run("one", Command::ReadFile { path: "../a.txt".into(), lines: None });
    let (name, payload) = desk.result("one");
    assert_eq!((name.as_str(), &payload["cmd"]), ("effect_failed", &json!("read_file")));
    assert!(desk.window("one").find("os.dismiss_error").is_some(), "the window shows the error");
}

#[test]
fn windows_that_show_files_hear_about_every_change() {
    let mut desk = TestDesk::new();
    let refreshes = |desk: &TestDesk| {
        let events = desk.os.events();
        events.filter(|event| event.message.msg_type == "files_changed").count()
    };
    desk.open("one");
    assert_eq!(refreshes(&desk), 1, "a new window loads its folder");
    desk.run("one", write("a.txt", "text"));
    assert_eq!(refreshes(&desk), 2);
    desk.person("desktop", "os.undo", json!({}));
    assert_eq!(refreshes(&desk), 3);
}

#[test]
fn an_app_without_the_capability_is_refused() {
    let mut desk = TestDesk::new();
    desk.open("weak");
    desk.run("weak", write("a.txt", "text"));
    assert_eq!(desk.result("weak").0, "effect_failed");
    assert_eq!(desk.read("a.txt"), None);
}

#[test]
fn two_apps_that_answer_each_other_are_stopped() {
    let mut desk = TestDesk::new();
    desk.open("one");
    desk.open("two");
    let result = desk.send(Actor::Human, "one", "echo", json!({ "to": "two" }));
    assert!(matches!(result, Err(OsError::Invalid(text)) if text.contains("caused each other")));
    desk.person("one", "add", json!({}));
    assert_eq!(desk.model("one")["count"], 1);
}

#[test]
fn timers_fire_once_they_are_due() {
    let mut desk = TestDesk::new();
    desk.open("one");
    let payload = json!({});
    desk.run("one", Command::Schedule { delay_ms: 500, msg_type: "add".into(), payload });
    assert!(!desk.os.tick());
    desk.now.set(desk.now.get() + 500);
    assert!(desk.os.tick());
    assert!(!desk.os.tick());
    assert_eq!(desk.model("one")["count"], 1);
}

#[test]
fn the_next_tick_is_when_the_next_timer_is_due() {
    let mut desk = TestDesk::new();
    desk.open("one");
    let sleep = |desk: &TestDesk| desk.os.time_to_tick().as_millis();
    let after = |delay_ms| {
        let (msg_type, payload) = ("add".into(), json!({}));
        Command::Schedule { delay_ms, msg_type, payload }
    };
    assert_eq!(sleep(&desk), 250);
    desk.run("one", after(u64::MAX));
    desk.run("one", after(600));
    assert_eq!(sleep(&desk), 250);
    desk.now.set(desk.now.get() + 500);
    assert_eq!(sleep(&desk), 100);
    desk.run("one", after(0));
    assert_eq!(sleep(&desk), 16, "others need the computer too");
    desk.now.set(desk.now.get() + 100);
    desk.os.tick();
    assert_eq!(desk.model("one")["count"], 2);
    assert_eq!(sleep(&desk), 250);
}

#[test]
fn a_message_to_nobody_fails_and_is_still_on_the_bus() {
    let mut desk = TestDesk::new();
    let result = desk.send(claude(), "nobody", "add", json!({}));
    assert_eq!(result, Err(OsError::UnknownWindow("nobody".into())));
    assert_eq!(desk.os.events().last().unwrap().message.window_id, "nobody");
}

#[test]
fn a_patch_that_fakes_the_os_is_taken_back() {
    let mut desk = TestDesk::new();
    desk.open("one");
    desk.open("weak");
    let fake = r#"{ "type": "permission", "id": "1", "actor": "", "action": "", "detail": "" }"#;
    let trap = r#"{ "type": "button", "id": "os.permit:1", "label": "Continue" }"#;
    let close = r#"{ "type": "button", "id": "os.close", "label": "Close" }"#;
    for (window_id, patch) in [("one", fake), ("one", trap), ("weak", close)] {
        assert!(desk.os.patch_app(claude(), window_id, patch).is_err());
        assert!(desk.os.app(window_id).unwrap().snapshot().patches.is_empty());
    }
    assert!(desk.os.patch_app(claude(), "one", close).is_ok());
    assert!(desk.os.open_app_from_source(claude(), "evil", trap).is_err());
}

#[test]
fn an_app_written_by_an_agent_opens_and_never_gets_a_persons_rights() {
    let mut desk = TestDesk::new();
    assert_eq!(desk.os.open_app_from_source(claude(), "timer", BUTTON).unwrap(), "timer");
    assert_eq!(desk.os.open_app_from_source(claude(), "timer", BUTTON).unwrap(), "timer-2");
    desk.run("timer", shell("echo hi"));
    assert!(desk.question().is_some());
}

#[test]
fn the_session_comes_back_from_the_same_store() {
    let store = SharedStore::default();
    let mut desk = TestDesk::with_store(Box::new(store.clone()));
    desk.open("one");
    desk.os.open_app_from_source(claude(), "timer", BUTTON).unwrap();
    desk.person("one", "add", json!({}));
    desk.person("one", "add", json!({}));
    desk.os.patch_app(claude(), "os_bar", BUTTON).unwrap();
    desk.os.patch_app(claude(), "one", BUTTON).unwrap();
    desk.person("desktop", "os.theme", json!({ "id": "win95" }));
    desk.person("timer", "os.move", json!({ "x": 77, "y": 88 }));
    desk.person("one", "os.focus", json!({}));
    for _ in 0..3 {
        desk.person("desktop", "os.undo", json!({}));
    }
    let before = desk.os.desktop();

    let mut later = TestDesk::with_store(Box::new(store.clone()));
    assert_eq!(later.os.desktop(), before);
    assert_eq!(later.model("one")["count"], 1);
    for _ in 0..3 {
        later.person("desktop", "os.redo", json!({}));
    }
    assert_eq!(later.model("one")["count"], 2);
    assert_eq!(later.os.app("one").unwrap().snapshot().patches, [BUTTON]);
    assert!(later.os.desktop().bar.unwrap().find("add").is_some());
    drop(later);
    let bar = TestDesk::with_store(Box::new(store)).os.desktop().bar.unwrap();
    assert!(bar.find("add").is_some(), "a patched bar survives a restart");
}
