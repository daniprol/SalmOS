//! Everything can be undone, and nothing but the person ends the undone future.

use os_core::{Actor, AppState, InMemoryEventStore, ToolCall, UiNode};
use serde_json::json;

use super::{agent_app, claude, delete, write};
use crate::harness::MockBrain;
use crate::runtime::test_app::{ALL, SharedStore, TestDesk};

fn labels(desk: &TestDesk) -> Vec<String> {
    desk.os.system_info().changes.into_iter().map(|change| change.label).collect()
}

#[test]
fn a_closed_window_comes_back_exactly_also_after_a_restart() {
    let store = SharedStore::default();
    let mut desk = TestDesk::with_store(Box::new(store.clone()));
    let ticks = agent_app(
        "",
        "if msg.type == 'go' or msg.type == 'tick' then
           m.n = m.n + 1
           return m, { cmd.schedule(1000, 'tick') }
         end",
    );
    desk.os.open_app_from_source(claude(), "clock", &ticks).unwrap();
    let button = "local old = view
        function view(m) local w = old(m) table.insert(w.children, Text('patched')) return w end";
    desk.os.patch_app(claude(), "clock", button).unwrap();
    desk.person("clock", "go", json!({}));
    desk.person("clock", "os.move", json!({ "x": 77, "y": 88 }));
    let before = desk.window("clock");

    desk.person("clock", "os.close", json!({}));
    assert_eq!(labels(&desk).last().unwrap(), "Closed Clock");
    desk.now.set(desk.now.get() + 5000);
    desk.os.tick();
    drop(desk);

    let mut desk = TestDesk::with_store(Box::new(store));
    assert!(desk.os.app("clock").is_none());
    desk.person("desktop", "os.undo", json!({}));
    assert_eq!(desk.window("clock"), before);
    desk.now.set(desk.now.get() + 5000);
    desk.os.tick();
    assert_eq!(desk.model("clock")["n"], 2, "its timer goes on");
}

#[test]
fn undo_goes_through_a_closed_window_one_step_at_a_time() {
    let mut desk = TestDesk::new();
    desk.open("one");
    desk.person("one", "add", json!({}));
    desk.person("one", "os.close", json!({}));
    desk.person("desktop", "os.undo", json!({}));
    assert_eq!(desk.model("one")["count"], 1);
    desk.person("desktop", "os.undo", json!({}));
    assert_eq!(desk.model("one")["count"], 0);
    desk.person("desktop", "os.travel", json!({ "position": 2 }));
    assert!(desk.os.app("one").is_none());
}

#[test]
fn a_new_window_never_gets_the_id_of_one_that_undo_can_reach() {
    let mut desk = TestDesk::new();
    desk.open("pad");
    desk.person("pad", "body", json!({ "value": "old draft" }));
    desk.person("pad", "os.close", json!({}));
    let id = desk.os.open_app_from_source(claude(), "pad", &agent_app("", "")).unwrap();
    assert_eq!(id, "pad-2");
    desk.person("desktop", "os.undo", json!({}));
    desk.person("desktop", "os.undo", json!({}));
    assert_eq!(desk.model("pad"), json!({ "body": "old draft" }));
    desk.person("desktop", "os.travel", json!({ "position": 3 }));
    assert_eq!(desk.model("pad-2"), json!({ "n": 0 }));
}

#[test]
fn closing_a_window_without_anything_in_it_keeps_the_undone_future() {
    let mut desk = TestDesk::new();
    desk.open("one");
    desk.person("one", "add", json!({}));
    desk.open("two");
    desk.person("desktop", "os.undo", json!({}));
    desk.person("two", "os.close", json!({}));
    desk.person("desktop", "os.redo", json!({}));
    assert_eq!(desk.model("one")["count"], 1);
}

#[test]
fn a_deleted_folder_comes_back_although_a_new_one_took_its_place() {
    let mut desk = TestDesk::new();
    desk.open("one");
    desk.run("one", write("docs/thesis.txt", "years of work"));
    desk.run("one", delete("docs"));
    let id = desk.question().unwrap().0;
    desk.person("desktop", "os.permit", json!({ "arg": id }));
    desk.run("one", write("docs/new.txt", "new"));
    desk.person("desktop", "os.undo", json!({}));
    desk.person("desktop", "os.undo", json!({}));
    assert_eq!(desk.read("docs/thesis.txt").as_deref(), Some("years of work"));
}

/// A desk with an app of an agent, whose person then wrote `a.txt`. That is the second step.
fn desk_with_work(clock: &str) -> TestDesk {
    let mut desk = TestDesk::new();
    desk.open("one");
    desk.os.open_app_from_source(claude(), "clock", clock).unwrap();
    desk.run("one", write("a.txt", "work"));
    desk
}

#[test]
fn what_an_agent_arranged_can_be_undone_and_redone() {
    let mut desk = TestDesk::new();
    desk.open("one");
    desk.open("two");
    let before = desk.os.desktop();
    let place = json!({ "x": 300, "y": 200 });
    desk.send(claude(), "desktop", "os.theme", json!({ "id": "win95" })).unwrap();
    desk.send(claude(), "two", "os.minimize", json!({})).unwrap();
    desk.send(claude(), "one", "os.move", place.clone()).unwrap();
    desk.send(claude(), "one", "os.move", place).unwrap();
    let clock = agent_app("", "if msg.type == 'go' then m.n = 7 end");
    desk.os.open_app_from_source(claude(), "clock", &clock).unwrap();
    desk.send(claude(), "clock", "os.resize", json!({ "w": 400, "h": 300 })).unwrap();
    let expected =
        ["Theme: 95", "Arranged Test", "Arranged Test", "Opened Clock", "Arranged Clock"];
    assert_eq!(labels(&desk), expected, "the second move changed nothing");
    let after = desk.os.desktop();

    desk.person("desktop", "os.travel", json!({ "position": 0 }));
    let back = desk.os.desktop();
    assert_eq!((&back.theme, &back.windows), (&before.theme, &before.windows));
    desk.person("desktop", "os.travel", json!({ "position": 5 }));
    let again = desk.os.desktop();
    assert_eq!((&again.theme, &again.windows), (&after.theme, &after.windows));
}

#[test]
fn undo_leaves_alone_what_a_person_arranged_since() {
    let mut desk = TestDesk::new();
    desk.open("one");
    desk.send(claude(), "one", "os.move", json!({ "x": 300, "y": 200 })).unwrap();
    desk.send(claude(), "desktop", "os.theme", json!({ "id": "win95" })).unwrap();
    desk.os.open_app_from_source(claude(), "clock", &agent_app("", "")).unwrap();
    desk.person("one", "os.move", json!({ "x": 50, "y": 60 }));
    desk.person("clock", "os.move", json!({ "x": 70, "y": 80 }));
    desk.person("desktop", "os.theme", json!({ "id": "salmon" }));
    let clock = desk.window("clock");

    desk.person("desktop", "os.travel", json!({ "position": 0 }));
    let one = desk.window("one");
    assert!(matches!(one, UiNode::Window { x: 50, y: 60, .. }), "{one:?}");
    assert_eq!(desk.os.theme(), "salmon");
    assert!(desk.os.app("clock").is_none());
    desk.person("desktop", "os.travel", json!({ "position": 3 }));
    assert_eq!(desk.window("clock"), clock, "it comes back where the person left it");
}

#[test]
fn an_agent_cannot_end_the_undone_future() {
    let clock = agent_app("", "m.n = m.n + 1");
    let mut desk = desk_with_work(&clock);
    desk.person("desktop", "os.travel", json!({ "position": 1 }));

    desk.os.request(claude(), "desktop", write("b.txt", "x"), &ALL).unwrap();
    let results = desk.os.take_results();
    let text = results[0].1.output.as_str().unwrap();
    assert!(!results[0].1.ok && text.contains("went back in the history"), "{text}");
    desk.os.request(claude(), "desktop", delete("missing.txt"), &ALL).unwrap();
    assert_eq!(desk.question(), None);
    let button = r#"{ "type": "separator" }"#;
    assert!(desk.os.patch_app(claude(), "one", button).is_err());
    assert!(desk.send(claude(), "one", "add", json!({})).is_err());
    assert!(desk.send(claude(), "clock", "os.close", json!({})).is_err());
    assert!(desk.send(claude(), "clock", "os.move", json!({ "x": 9, "y": 9 })).is_err());
    assert!(desk.os.open_app_from_source(claude(), "clock", &clock).is_err());
    assert_eq!((desk.read("b.txt"), &desk.model("one")["count"]), (None, &json!(0)));

    desk.person("desktop", "os.redo", json!({}));
    assert_eq!(desk.read("a.txt").as_deref(), Some("work"));
    desk.send(claude(), "one", "add", json!({})).unwrap();
}

#[test]
fn a_timer_cannot_end_the_undone_future() {
    let ticks = agent_app(
        "'fs_write'",
        "if msg.type == 'go' then return m, { cmd.schedule(1000, 'tick') } end
         if msg.type == 'tick' then
           m.n = m.n + 1
           return m, { cmd.schedule(1000, 'tick'), cmd.write_file('ticks.txt', m.n) }
         end",
    );
    let mut desk = desk_with_work(&ticks);
    desk.person("clock", "go", json!({}));
    desk.person("desktop", "os.travel", json!({ "position": 1 }));
    for _ in 0..3 {
        desk.now.set(desk.now.get() + 1000);
        desk.os.tick();
    }
    assert_eq!(desk.model("clock")["n"], 3, "the clock goes on");
    assert_eq!(desk.read("ticks.txt"), None);
    desk.person("desktop", "os.redo", json!({}));
    assert_eq!(desk.read("a.txt").as_deref(), Some("work"));
}

#[test]
fn an_app_that_cannot_start_loses_nothing() {
    let store = SharedStore::default();
    let mut desk = TestDesk::with_store(Box::new(store.clone()));
    desk.open("pad");
    desk.person("pad", "body", json!({ "value": "unsaved words" }));
    desk.person("pad", "os.move", json!({ "x": 77, "y": 88 }));
    let before = desk.window("pad");
    drop(desk);

    let mut broken = TestDesk::without_pad(Box::new(store.clone()));
    let window = serde_json::to_string(&broken.window("pad")).unwrap();
    assert!(window.contains("This app can't start: no app called `pad`"), "{window}");
    broken.open("one");
    broken.person("one", "add", json!({}));
    drop(broken);

    let mut desk = TestDesk::with_store(Box::new(store));
    assert_eq!(desk.window("pad"), before);
    assert_eq!(desk.model("pad")["body"], "unsaved words");
}

#[test]
fn a_new_request_to_the_agent_is_a_new_start() {
    let separator = r#"{ "type": "separator" }"#.to_string();
    let patch =
        ToolCall::PatchWindow { window_id: "one".into(), lua: separator, new_window: false };
    let brain = MockBrain::new(vec![vec![patch]]);
    let store = Box::new(InMemoryEventStore::default());
    let mut desk = TestDesk::with_brain(store, Some(Box::new(brain)));
    desk.open("one");
    desk.person("one", "add", json!({}));
    desk.person("desktop", "os.undo", json!({}));
    desk.person("one", "os.ask", json!({ "prompt": "make it different" }));
    assert!(desk.os.run_until_idle(super::LONG));
    let AppState { patches, .. } = desk.os.app("one").unwrap().snapshot();
    assert_eq!(patches.len(), 1);
    assert_eq!(labels(&desk), ["Test: new code"]);
    let redo = desk.send(Actor::Human, "desktop", "os.redo", json!({}));
    assert!(redo.is_err());
}

#[test]
fn undo_in_the_agent_box_takes_back_a_whole_new_desk() {
    let send = |window_id: &str, msg_type: &str, payload| ToolCall::SendMessage {
        window_id: window_id.into(),
        msg_type: msg_type.into(),
        payload,
    };
    let timer = ToolCall::PatchWindow {
        window_id: "timer".into(),
        lua: agent_app("", "if msg.type == 'go' then m.n = 1 end"),
        new_window: true,
    };
    let brain = MockBrain::new(vec![vec![
        send("desktop", "os.theme", json!({ "id": "win95" })),
        timer,
        send("timer", "go", json!({})),
        send("one", "os.minimize", json!({})),
    ]]);
    let store = Box::new(InMemoryEventStore::default());
    let mut desk = TestDesk::with_brain(store, Some(Box::new(brain)));
    desk.open("one");
    let before = desk.os.desktop();
    desk.person("desktop", "os.ask", json!({ "prompt": "set up my desk for studying" }));
    assert!(desk.os.run_until_idle(super::LONG));
    assert_eq!(desk.model("timer")["n"], 1);

    let request = desk.os.desktop().agent.exchanges.pop().unwrap();
    desk.person("desktop", "os.travel", json!({ "position": request.undo_to.unwrap() }));
    let after = desk.os.desktop();
    assert_eq!((after.theme, after.windows), (before.theme, before.windows));
}
