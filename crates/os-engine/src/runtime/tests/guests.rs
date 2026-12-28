//! A guest can go back in the history, but never makes it impossible to redo the work of others.

use os_core::{Actor, InMemoryEventStore, ToolCall};
use serde_json::json;

use super::{agent_app, write};
use crate::harness::MockBrain;
use crate::runtime::test_app::{ALL, TestDesk};

fn ana() -> Actor {
    Actor::Remote("ana".into())
}

/// The person clicked in `one`, and then wrote `a.txt`: three changes in two steps.
fn desk_with_work() -> TestDesk {
    let mut desk = TestDesk::new();
    desk.open("one");
    desk.person("one", "add", json!({}));
    desk.run("one", write("a.txt", "work"));
    desk
}

fn go_back(desk: &mut TestDesk) {
    desk.send(ana(), "desktop", "os.travel", json!({ "position": 0 })).unwrap();
    assert_eq!((desk.read("a.txt"), &desk.model("one")["count"]), (None, &json!(0)));
}

fn expect_all_back(desk: &mut TestDesk) {
    desk.person("desktop", "os.travel", json!({ "position": 3 }));
    assert_eq!(desk.read("a.txt").as_deref(), Some("work"));
    assert_eq!(desk.model("one")["count"], 1);
}

#[test]
fn a_guest_cannot_end_the_undone_future() {
    let mut desk = desk_with_work();
    go_back(&mut desk);

    let error = desk.send(ana(), "one", "add", json!({})).unwrap_err().to_string();
    assert!(error.contains("nobody could redo"), "{error}");
    desk.os.request(ana(), "one", write("b.txt", "x"), &ALL).unwrap();
    assert_eq!((desk.question(), desk.read("b.txt")), (None, None));

    expect_all_back(&mut desk);
    desk.send(ana(), "one", "add", json!({})).unwrap();
    assert_eq!(desk.model("one")["count"], 2);
}

#[test]
fn a_guest_can_take_back_their_own_step_and_do_something_else() {
    let mut desk = desk_with_work();
    desk.send(ana(), "one", "add", json!({})).unwrap();
    desk.send(ana(), "desktop", "os.undo", json!({})).unwrap();
    desk.send(ana(), "one", "type", json!({ "value": "better" })).unwrap();
    assert_eq!(desk.model("one")["text"], "better");

    desk.send(ana(), "desktop", "os.undo", json!({})).unwrap();
    desk.send(ana(), "desktop", "os.undo", json!({})).unwrap();
    assert!(desk.send(ana(), "one", "add", json!({})).is_err(), "now it is also the person's work");
    let ben = Actor::Remote("ben".into());
    assert!(desk.send(ben, "one", "add", json!({})).is_err());
}

#[test]
fn a_yes_to_a_guest_who_went_back_meanwhile_ends_nothing() {
    let mut desk = desk_with_work();
    desk.write("old.txt", "old");
    desk.os.request(ana(), "one", write("old.txt", "new"), &ALL).unwrap();
    let id = desk.question().unwrap().0;
    go_back(&mut desk);
    desk.person("desktop", "os.permit", json!({ "arg": id }));
    assert_eq!(desk.read("old.txt").as_deref(), Some("old"));
    expect_all_back(&mut desk);
}

#[test]
fn a_guest_cannot_end_it_through_the_agent() {
    let source = agent_app("", "");
    let open = ToolCall::PatchWindow {
        window_id: "clock".into(),
        lua: source,
        new_window: true,
        old: String::new(),
    };
    let brain = MockBrain::new(vec![vec![open]]);
    let store = Box::new(InMemoryEventStore::default());
    let mut desk = TestDesk::with_brain(store, Some(Box::new(brain)));
    desk.open("one");
    desk.person("one", "add", json!({}));
    desk.run("one", write("a.txt", "work"));
    go_back(&mut desk);
    desk.send(ana(), "desktop", "os.ask", json!({ "prompt": "make a clock" })).unwrap();
    assert!(desk.os.run_until_idle(super::LONG));
    assert!(desk.os.app("clock").is_none());
    expect_all_back(&mut desk);
}
