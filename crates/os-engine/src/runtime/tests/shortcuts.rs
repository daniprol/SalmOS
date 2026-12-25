//! The person changes the shortcuts, and an agent can only propose one.

use os_core::{Actor, InMemoryEventStore, Keys, OsError, ToolCall};
use serde_json::{Value, json};

use super::{LONG, claude};
use crate::harness::MockBrain;
use crate::runtime::test_app::{SharedStore, TestDesk};

fn keys_of(desk: &TestDesk, action: &str) -> String {
    let keys = desk.os.shortcuts().keys_of(action).iter().map(Keys::to_string).collect::<Vec<_>>();
    keys.join(" ")
}

fn set(desk: &mut TestDesk, key: &str, value: Value) -> Result<(), OsError> {
    let payload = json!({ "key": key, "value": value });
    desk.send(Actor::Human, "desktop", "os.setting", payload)
}

#[test]
fn new_keys_last_and_can_be_the_usual_ones_again() {
    let store = SharedStore::default();
    let mut desk = TestDesk::with_store(Box::new(store.clone()));
    set(&mut desk, "shortcuts.ask", json!("alt+q")).unwrap();
    set(&mut desk, "shortcuts.open:one", json!("ctrl+k")).unwrap();
    set(&mut desk, "shortcuts.ask:Tidy up. Then stop.", json!("alt+t")).unwrap();
    drop(desk);

    let mut desk = TestDesk::with_store(Box::new(store));
    let shown = desk.os.desktop().shortcuts;
    assert_eq!(shown, desk.os.system_info().shortcuts);
    assert_eq!(shown.find(&"ctrl+k".parse().unwrap()).unwrap().name, "Open one");
    assert_eq!(keys_of(&desk, "ask:Tidy up. Then stop."), "alt+t");
    let error = set(&mut desk, "shortcuts.ask", Value::Null).unwrap_err().to_string();
    assert!(error.contains("taken by \"Open one\""), "{error}");
    set(&mut desk, "shortcuts", json!({})).unwrap();
    assert_eq!(keys_of(&desk, "ask"), "ctrl+k");
    assert!(desk.os.settings.shortcuts.is_empty());
}

#[test]
fn a_setting_for_shortcuts_that_makes_no_sense_changes_nothing() {
    let mut desk = TestDesk::new();
    for (key, value) in [
        ("shortcuts", json!({ "ask": "f1" })),
        ("shortcuts/ask", json!("alt+q")),
        ("shortcuts.ask", json!(7)),
        ("shortcuts.ask", json!("q")),
        ("shortcuts.dance", json!("alt+q")),
    ] {
        assert!(set(&mut desk, key, value).is_err(), "{key}");
    }
    assert!(desk.os.settings.shortcuts.is_empty());
}

/// An agent that sends `os.setting`, and the question that comes of it.
fn proposed(key: &str, value: Value) -> (TestDesk, Option<String>) {
    let call = ToolCall::SendMessage {
        window_id: "desktop".into(),
        msg_type: "os.setting".into(),
        payload: json!({ "key": key, "value": value }),
    };
    let brain = MockBrain::new(vec![vec![call]]);
    let store = Box::new(InMemoryEventStore::default());
    let mut desk = TestDesk::with_brain(store, Some(Box::new(brain)));
    desk.person("desktop", "os.ask", json!({ "prompt": "give me a shortcut" }));
    assert!(desk.os.run_until_idle(LONG));
    let question = desk.os.desktop().questions.first().map(|question| format!("{question:?}"));
    (desk, question)
}

#[test]
fn an_agent_proposes_a_shortcut_and_the_person_decides() {
    let (mut desk, question) = proposed("shortcuts.open:one", json!("alt+n"));
    let question = question.unwrap();
    assert!(question.contains("The agent wants to change a keyboard shortcut"), "{question}");
    let alt_n = "alt+n".parse::<Keys>().unwrap().for_people();
    assert!(question.contains(&format!("open:one: {alt_n}")), "{question}");
    assert_eq!(keys_of(&desk, "open:one"), "", "nothing before the answer");
    let (id, ..) = desk.question().unwrap();
    desk.person("desktop", "os.permit", json!({ "arg": id }));
    assert_eq!(keys_of(&desk, "open:one"), "alt+n");
}

#[test]
fn nobody_is_asked_about_a_shortcut_that_cannot_be() {
    for (key, value) in [
        ("shortcuts.open:one", json!("ctrl+w")),
        ("shortcuts.open:nothing", json!("alt+n")),
        ("shortcuts.ask:delete all", json!("alt+n")),
        ("shortcuts", json!({})),
        ("suggestions", json!(false)),
    ] {
        let (desk, question) = proposed(key, value);
        assert_eq!(question, None, "{key}");
        assert_eq!(desk.os.settings, os_core::Settings::default(), "{key}");
    }
}

#[test]
fn nobody_else_changes_a_shortcut_with_a_message() {
    let mut desk = TestDesk::new();
    let payload = json!({ "key": "shortcuts.ask", "value": "alt+q" });
    for actor in [claude(), Actor::Remote("ana".into()), Actor::System] {
        let result = desk.send(actor, "desktop", "os.setting", payload.clone());
        assert!(matches!(result, Err(OsError::Denied(_))));
    }
    assert_eq!(keys_of(&desk, "ask"), "ctrl+k");
}
