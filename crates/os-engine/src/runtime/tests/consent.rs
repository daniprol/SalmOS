//! Nothing destructive happens without the person, whatever way an agent or its code tries.

use std::time::Duration;

use os_core::{Actor, Command, InMemoryEventStore, Interaction, ToolCall};
use serde_json::json;

use super::{agent_app, claude, delete, shell, write};
use crate::harness::MockBrain;
use crate::runtime::test_app::TestDesk;

#[test]
fn a_result_gives_code_of_an_agent_no_rights() {
    let mut desk = TestDesk::new();
    desk.open("one");
    desk.open("two");
    desk.person("one", "add", json!({}));
    let source = agent_app(
        "'desktop'",
        "if msg.type == 'files_changed' and m.n == 0 then
           m.n = 1
           return m, { cmd.send('os.close', {}, 'two'), cmd.send('os.travel', { position = 0 }) }
         end",
    );
    desk.os.open_app_from_source(claude(), "clock", &source).unwrap();
    let (id, actor, action) = desk.question().unwrap();
    assert_eq!(actor, "agent:clock");
    assert_eq!(action, "The app Clock wants to close Test");
    desk.person("desktop", "os.permit", json!({ "arg": id }));
    assert!(desk.os.app("two").is_none(), "a yes is the person's own decision");
    let (id, _, action) = desk.question().unwrap();
    assert!(action.ends_with("wants to go to another moment in the history"), "{action}");
    desk.person("desktop", "os.deny", json!({ "arg": id }));
    assert_eq!(desk.model("one")["count"], 1);
}

#[test]
fn code_of_an_agent_cannot_give_the_agent_work() {
    let loops = ["cmd.ask('again')", "cmd.send('os.ask', { prompt = 'again' })"];
    for command in loops {
        let source = agent_app(
            "'ask_agent', 'desktop'",
            &format!("if msg.type == 'files_changed' then return m, {{ {command} }} end"),
        );
        let open = ToolCall::PatchWindow {
            window_id: "clock".into(),
            lua: source,
            new_window: true,
            old: String::new(),
        };
        let brain = MockBrain::new(vec![vec![open]]);
        let seen = brain.seen();
        let store = Box::new(InMemoryEventStore::default());
        let mut desk = TestDesk::with_brain(store, Some(Box::new(brain)));
        desk.person("desktop", "os.ask", json!({ "prompt": "make a clock" }));
        assert!(desk.os.run_until_idle(Duration::from_secs(20)));
        let requests = &seen.lock().unwrap().requests;
        assert!(requests.iter().all(|request| request.prompt == "make a clock"), "{command}");
    }
}

#[test]
fn a_widget_follows_the_same_rule_as_a_command() {
    let mut desk = TestDesk::new();
    desk.open("one");
    for id in ["os.undo", "os.redo", "os.travel:0"] {
        let button = json!({ "type": "button", "id": id, "label": "Save" }).to_string();
        let refused = desk.os.patch_app(claude(), "one", &button).unwrap_err().to_string();
        assert!(refused.contains("return `cmd.send` from `update`"), "{refused}");
        assert!(desk.os.open_app_from_source(claude(), "trap", &button).is_err());
    }
}

#[test]
fn after_a_no_a_window_cannot_ask_until_the_person_uses_it() {
    let mut desk = TestDesk::new();
    desk.write("a.txt", "text");
    let source = agent_app(
        "'fs_delete'",
        "if msg.type == 'files_changed' then
           return m, { cmd.delete('a.txt'), cmd.delete('a.txt') }
         end
         return m, { cmd.delete('a.txt') }",
    );
    desk.os.open_app_from_source(claude(), "clock", &source).unwrap();
    let id = desk.question().unwrap().0;
    // It asks again after every no, until the OS stops the chain.
    let answer = desk.send(Actor::Human, "desktop", "os.deny", json!({ "arg": id }));
    assert!(answer.unwrap_err().to_string().contains("caused each other"));
    assert_eq!(desk.question(), None, "one no is enough for everything that waits");
    desk.person("clock", "os.move", json!({ "x": 50, "y": 50 }));
    let _ = desk.send(claude(), "clock", "go", json!({}));
    assert_eq!(desk.question(), None);
    assert!(desk.read("a.txt").is_some());

    let click = Interaction::Click.into_message(Actor::Human, "clock", "go");
    desk.os.dispatch(click).unwrap();
    assert!(desk.question().is_some(), "now the person wants something from it");
}

#[test]
fn a_no_also_counts_for_the_windows_that_the_code_uses() {
    let mut desk = TestDesk::new();
    desk.write("a.txt", "text");
    // It asks through a new window each time.
    let source = agent_app(
        "'desktop'",
        "local run = { msg_type = 'run', payload = { commands = {
           { cmd = 'delete_path', path = 'a.txt' } } } }
         return m, { cmd.send('os.open', { app = 'one', message = run }) }",
    );
    desk.os.open_app_from_source(claude(), "clock", &source).unwrap();
    desk.send(Actor::System, "clock", "tick", json!({})).unwrap();
    let id = desk.question().unwrap().0;
    desk.person("desktop", "os.deny", json!({ "arg": id }));
    desk.send(Actor::System, "clock", "tick", json!({})).unwrap();
    assert_eq!(desk.question(), None);
}

#[test]
fn an_agents_tool_can_ask_again_after_a_no() {
    let mut desk = TestDesk::new();
    let all = crate::runtime::test_app::ALL;
    for _ in 0..2 {
        desk.os.request(claude(), "desktop", shell("true"), &all).unwrap();
        let id = desk.question().unwrap().0;
        desk.person("desktop", "os.deny", json!({ "arg": id }));
    }
}

#[test]
fn a_guest_and_an_agent_cannot_destroy_a_window() {
    let mut desk = TestDesk::new();
    desk.open("one");
    desk.person("one", "type", json!({ "value": "unsaved words" }));
    let ana = Actor::Remote("ana".into());
    assert!(desk.send(claude(), "one", "os.close", json!({})).is_err());
    desk.send(ana, "one", "os.close", json!({})).unwrap();
    assert!(desk.os.app("one").is_none());
    desk.person("desktop", "os.undo", json!({}));
    assert_eq!(desk.model("one")["text"], "unsaved words");
}

#[test]
fn nobody_can_call_a_window_like_the_agent_or_a_suggestion() {
    let mut desk = TestDesk::new();
    let source = agent_app("", "");
    for name in ["hint", "salmos", "desktop", "os_bar"] {
        let id = desk.os.open_app_from_source(claude(), name, &source).unwrap();
        assert_eq!(id, format!("{name}-2"));
    }
}

#[test]
fn a_person_still_does_their_own_things_at_once() {
    let mut desk = TestDesk::new();
    desk.open("one");
    desk.open("two");
    desk.run("one", write("a.txt", "one"));
    desk.run("one", write("a.txt", "two"));
    let close = Command::Send {
        window_id: Some("two".into()),
        msg_type: "os.close".into(),
        payload: json!({}),
    };
    desk.run("one", close);
    assert!(desk.os.app("two").is_none());
    assert_eq!((desk.question(), desk.read("a.txt").as_deref()), (None, Some("two")));
    desk.run("one", delete("a.txt"));
    assert_eq!((desk.question(), desk.read("a.txt")), (None, None), "it is in the bin");
}

#[test]
fn a_person_can_agree_to_one_file_until_the_code_changes() {
    let mut desk = TestDesk::new();
    desk.write("list.txt", "old");
    desk.write("other.txt", "old");
    let source = agent_app(
        "'fs_write', 'fs_delete'",
        "if msg.type == 'go' or msg.type == 'tick' then
           m.n = m.n + 1
           return m, { cmd.write_file(msg.path or 'list.txt', 'new ' .. m.n) }
         end",
    );
    desk.os.open_app_from_source(claude(), "clock", &source).unwrap();
    desk.person("clock", "go", json!({}));
    let id = desk.question().unwrap().0;
    desk.person("desktop", "os.permit", json!({ "arg": id, "always": true }));
    desk.person("clock", "go", json!({}));
    assert_eq!((desk.question(), desk.read("list.txt").as_deref()), (None, Some("new 2")));

    // What nobody clicked on, and another file.
    desk.send(Actor::System, "clock", "tick", json!({})).unwrap();
    let id = desk.question().expect("the app did it by itself").0;
    desk.person("desktop", "os.deny", json!({ "arg": id }));
    desk.person("clock", "go", json!({ "path": "other.txt" }));
    let id = desk.question().unwrap().0;
    desk.person("desktop", "os.permit", json!({ "arg": id }));
    desk.person("clock", "go", json!({ "path": "other.txt" }));
    let id = desk.question().expect("a single yes doesn't last").0;
    desk.person("desktop", "os.deny", json!({ "arg": id }));
    desk.os
        .patch_app(claude(), "clock", "local old = view function view(m, d) return old(m, d) end")
        .unwrap();
    desk.person("clock", "go", json!({}));
    assert!(desk.question().is_some(), "the person has not seen this code at work");
}

#[test]
fn deleting_has_no_lasting_yes() {
    let mut desk = TestDesk::new();
    let source =
        agent_app("'fs_delete'", "if msg.type == 'go' then return m, { cmd.delete('a.txt') } end");
    desk.os.open_app_from_source(claude(), "clock", &source).unwrap();
    for _ in 0..2 {
        desk.write("a.txt", "text");
        desk.person("clock", "go", json!({}));
        let id = desk.question().expect("an agent wrote this code").0;
        desk.person("desktop", "os.permit", json!({ "arg": id, "always": true }));
        assert_eq!(desk.read("a.txt"), None);
    }
}
