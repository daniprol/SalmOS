//! A private app, such as Mail: its words are nowhere but in the app.

use os_core::{BouncerDecision, Command, EventStore, InMemoryEventStore};
use serde_json::{Value, json};

use super::{LONG, claude};
use crate::harness::MockBrain;
use crate::jobs::JobResult;
use crate::runtime::test_app::{LETTERS, SharedStore, TestDesk};

const WORDS: &str = "my secret words";

/// Everything that is stored, as text.
fn stored(store: &SharedStore) -> String {
    let events = store.events_since(0).unwrap();
    format!("{events:?} {:?} {:?}", store.value("session").unwrap(), store.changes().unwrap())
}

#[test]
fn what_a_person_writes_in_a_private_app_is_not_stored() {
    let store = SharedStore::default();
    let mut desk = TestDesk::with_store(Box::new(store.clone()));
    desk.open(LETTERS);
    desk.person(LETTERS, "type", json!({ "value": WORDS }));
    desk.person(LETTERS, "add", json!({}));
    assert_eq!(desk.model(LETTERS)["text"], WORDS, "the app has them");
    let last = desk.os.events().find(|event| event.message.msg_type == "type").unwrap();
    assert_eq!((last.seq > 0, &last.message.payload), (true, &json!({})));

    desk.run(LETTERS, Command::ReportError { error: WORDS.into() });
    assert!(desk.window(LETTERS).find("os.dismiss_error").is_some());
    assert!(!stored(&store).contains(WORDS), "{}", stored(&store));

    // The next start has what the app keeps.
    drop(desk);
    let mut desk = TestDesk::with_store(Box::new(store.clone()));
    assert_eq!(
        (&desk.model(LETTERS)["count"], &desk.model(LETTERS)["text"]),
        (&json!(1), &json!(""))
    );
    assert!(desk.window(LETTERS).find("os.dismiss_error").is_none());

    desk.person(LETTERS, "type", json!({ "value": WORDS }));
    desk.person(LETTERS, "os.close", json!({}));
    assert!(!stored(&store).contains(WORDS));
}

#[test]
fn nothing_is_suggested_in_a_private_app() {
    let hint = BouncerDecision::WakeLlm { prompt: "Answer it".into() };
    let brain = MockBrain::new(vec![]).with_decisions(vec![hint]);
    let mut desk =
        TestDesk::with_brain(Box::new(InMemoryEventStore::default()), Some(Box::new(brain)));
    desk.open(LETTERS);
    desk.open("weak");
    let mut has_hint = |window: &str| {
        desk.person(window, "add", json!({}));
        desk.now.set(desk.now.get() + 60_000);
        assert!(desk.os.run_until_idle(LONG));
        desk.window(window).find("os.accept_ghost").is_some()
    };
    assert_eq!((has_hint(LETTERS), has_hint("weak")), (false, true));
}

#[test]
fn an_agent_sees_what_the_app_shows_it() {
    let mut desk = TestDesk::new();
    desk.open(LETTERS);
    let seen = desk.os.inspect(LETTERS).unwrap();
    assert_eq!(seen["widgets"]["title"], "Letters");
}

#[test]
fn the_text_that_an_agent_gives_a_service_is_not_stored() {
    let store = SharedStore::default();
    let mut desk = TestDesk::with_store(Box::new(store.clone()));
    let tool = "github.add_issue_comment".into();
    let command = Command::UseService { tool, arguments: json!({ "body": WORDS }) };
    desk.os.request(claude(), "desktop", command, &[]).unwrap();
    assert!(stored(&store).contains("use_service"));
    assert!(!stored(&store).contains(WORDS));
}

#[test]
fn news_reach_every_window_of_the_app_in_order_and_are_not_stored() {
    let store = SharedStore::default();
    let mut desk = TestDesk::with_store(Box::new(store.clone()));
    for app in ["one", "one", "two"] {
        desk.open(app);
    }
    let report = desk.os.jobs.reporter();
    for number in 1..=3 {
        report(JobResult::News { app: "one", payload: json!({ "number": number, "text": WORDS }) });
    }
    assert_eq!(desk.os.jobs.pending(), 0, "nobody waits for news");
    desk.os.tick();
    let last = |desk: &TestDesk, id: &str| -> Value { desk.result(id).1["number"].clone() };
    assert_eq!((last(&desk, "one"), last(&desk, "one-2")), (json!(3), json!(3)));
    assert_eq!(desk.model("two")["result"], Value::Null);
    let events = format!("{:?}", store.events_since(0).unwrap());
    assert!(!events.contains(WORDS));
}

#[test]
fn the_desktop_says_how_many_new_things_wait() {
    let mut desk = TestDesk::new();
    desk.open("one");
    desk.open(LETTERS);
    assert!(desk.os.desktop().news.is_empty());
    desk.person(LETTERS, "add", json!({}));
    desk.person(LETTERS, "add", json!({}));
    desk.person(LETTERS, "os.minimize", json!({}));
    assert_eq!(desk.os.desktop().news, [(LETTERS.to_string(), 2)].into());
}

#[test]
fn what_an_agent_sends_a_private_app_later_is_not_stored() {
    let store = SharedStore::default();
    let mut desk = TestDesk::with_store(Box::new(store.clone()));
    desk.open(LETTERS);
    let later = |payload| Command::Schedule { delay_ms: 1000, msg_type: "type".into(), payload };
    desk.os.request(claude(), LETTERS, later(json!({ "value": WORDS })), &[]).unwrap();
    assert!(!store.stored().contains(WORDS), "{}", store.stored());
    desk.now.set(desk.now.get() + 1000);
    desk.os.tick();
    assert_eq!(desk.model(LETTERS)["text"], WORDS, "the app gets them");
    assert!(!store.stored().contains(WORDS), "{}", store.stored());

    // After a restart they are gone, and nothing half comes to the app.
    desk.os.request(claude(), LETTERS, later(json!({ "value": WORDS })), &[]).unwrap();
    drop(desk);
    let mut desk = TestDesk::with_store(Box::new(store.clone()));
    desk.now.set(desk.now.get() + 60_000);
    desk.os.tick();
    assert_eq!(desk.model(LETTERS)["text"], "");
    assert!(!store.stored().contains(WORDS));
}
