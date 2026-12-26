//! Settings last, keys are never written down, and only the person can change either.

use std::sync::{Arc, Mutex};

use os_core::Language::{English, German};
use os_core::language::speak;
use os_core::{
    Actor, CallStatus, EventStore, InMemoryEventStore, OsError, Secrets, Tier, ToolCall, UiNode,
    Usage, tr,
};
use serde_json::json;

use super::{LONG, claude};
use crate::harness::MockBrain;
use crate::runtime::test_app::{SharedStore, TestDesk};

#[test]
fn a_setting_lasts_and_must_exist_and_fit() {
    let store = SharedStore::default();
    let mut desk = TestDesk::with_store(Box::new(store.clone()));
    assert!(desk.os.system_info().settings.suggestions);
    desk.person("desktop", "os.setting", json!({ "arg": "suggestions", "checked": false }));
    drop(desk);

    let mut desk = TestDesk::with_store(Box::new(store));
    assert!(!desk.os.system_info().settings.suggestions);
    for (payload, problem) in [
        (json!({ "key": "speed", "value": 1 }), "no setting `speed`"),
        (json!({ "key": "suggestions", "value": "often" }), "`suggestions`: invalid type"),
        (json!({ "key": "suggestions" }), "needs `value`"),
    ] {
        let error = desk.send(Actor::Human, "desktop", "os.setting", payload).unwrap_err();
        assert!(error.to_string().contains(problem), "{error}");
    }
    assert!(!desk.os.system_info().settings.suggestions);
}

#[test]
fn the_language_changes_everything_at_once_and_lasts() {
    let store = SharedStore::default();
    let mut desk = TestDesk::with_store(Box::new(store.clone()));
    desk.person("desktop", "os.setting", json!({ "key": "language", "value": "es" }));
    assert_eq!((tr("Undo"), desk.os.system_info().computer_language), ("Deshacer", English));
    drop(desk);

    // Another thread, such as that of the next start, speaks the language of the computer.
    speak(German);
    let mut desk = TestDesk::with_store(Box::new(store));
    assert_eq!((tr("Undo"), desk.os.system_info().computer_language), ("Deshacer", German));
    desk.person("desktop", "os.setting", json!({ "key": "language", "value": null }));
    assert_eq!(tr("Undo"), "Rückgängig");
    let klingon = json!({ "key": "language", "value": "tlh" });
    assert!(desk.send(Actor::Human, "desktop", "os.setting", klingon).is_err());
}

#[test]
fn only_the_person_here_changes_settings_and_enters_keys() {
    let mut desk = TestDesk::new();
    let payload = json!({ "key": "suggestions", "name": "anthropic", "value": false });
    for actor in [claude(), Actor::Remote("ana".into()), Actor::System] {
        for msg_type in ["os.setting", "os.secret"] {
            let result = desk.send(actor.clone(), "desktop", msg_type, payload.clone());
            assert!(matches!(result, Err(OsError::Denied(_))), "{actor} {msg_type}: {result:?}");
        }
    }
    assert!(desk.os.system_info().settings.suggestions);
}

/// Everything that a test kept, as `(name, key)`.
type Kept = Arc<Mutex<Vec<(String, String)>>>;

fn with_secrets(desk: &mut TestDesk) -> Kept {
    let kept = Kept::default();
    let safe = kept.clone();
    desk.os.secrets = Some(Secrets {
        names: Vec::new(),
        place: Box::new(|| "a safe".into()),
        keep: Arc::new(move |name, key| {
            if key == "wrong" {
                return Err(OsError::Store("the safe is locked".into()));
            }
            safe.lock().unwrap().push((name.into(), key.into()));
            Ok(())
        }),
    });
    kept
}

#[test]
fn a_key_goes_to_its_place_and_nowhere_else() {
    let store = SharedStore::default();
    let mut desk = TestDesk::with_store(Box::new(store.clone()));
    desk.open("one");
    let kept = with_secrets(&mut desk);
    let mut enter = |key: &str| {
        let payload = json!({ "arg": "anthropic", "value": key, "submit": true });
        desk.person("one", "os.secret", payload);
        assert!(desk.os.run_until_idle(LONG));
        (desk.os.system_info().secrets, format!("{:?}", desk.os.desktop()))
    };
    let (names, screen) = enter(" sk-123 ");
    assert_eq!(names, ["anthropic"]);
    assert!(!screen.contains("sk-123"));
    let (names, screen) = enter("wrong");
    assert_eq!(names, ["anthropic"], "the old one is still there");
    assert!(screen.contains("The key for anthropic was not kept"), "{screen}");
    assert_eq!(enter("").0, Vec::<String>::new());

    let expected = [("anthropic", "sk-123"), ("anthropic", "")];
    let kept = kept.lock().unwrap().clone();
    assert_eq!(kept, expected.map(|(name, key)| (name.to_string(), key.to_string())));
    let written = format!("{:?}", store.events_since(0).unwrap());
    assert!(written.contains("os.secret") && !written.contains("sk-123"), "{written}");
}

#[test]
fn no_other_input_can_ask_for_a_secret() {
    let mut desk = TestDesk::new();
    desk.open("one");
    let input =
        |id: &str, secret: bool| json!({ "type": "input", "id": id, "secret": secret }).to_string();
    for (id, secret) in [("password", true), ("os.secret:anthropic", false)] {
        let error = desk.os.patch_app(claude(), "one", &input(id, secret)).unwrap_err();
        assert!(error.to_string().contains("an input with `secret`"), "{error}");
    }
    let phishing = desk.os.patch_app(claude(), "one", &input("os.secret:anthropic", true));
    assert!(phishing.unwrap_err().to_string().contains("only an original app"));
}

#[test]
fn every_call_to_a_model_is_stored() {
    let usage = Usage {
        tier: Tier::Architect,
        provider: "test".into(),
        model: "large".into(),
        input_tokens: 100,
        cached_tokens: 0,
        cache_write_tokens: 0,
        output_tokens: 10,
        cost_usd: Some(0.5),
        first_token_ms: None,
        latency_ms: 20,
        status: CallStatus::Ok,
    };
    let reply = ToolCall::Reply { text: "hello".into() };
    let brain = MockBrain::new(vec![vec![reply]]).with_usage(usage.clone());
    let store = Box::new(InMemoryEventStore::default());
    let mut desk = TestDesk::with_brain(store, Some(Box::new(brain)));
    desk.open("one");
    desk.person("one", "os.ask", json!({ "prompt": "say hello" }));
    // Nobody waits for the answer anymore, but it still costs.
    desk.person("one", "os.cancel", json!({}));
    assert!(desk.os.run_until_idle(LONG));

    let calls = desk.os.store().llm_calls_since(0).unwrap();
    assert_eq!(calls.len(), 1);
    assert_eq!((calls[0].window_id.as_str(), &calls[0].usage), ("one", &usage));
    assert!(calls[0].task_id.is_some());
    assert!(matches!(desk.window("one"), UiNode::Window { .. }));
}
