//! No app can keep the OS busy, or keep the person out of it.

use serde_json::json;

use super::{agent_app, claude};
use crate::runtime::MAX_TIMERS;
use crate::runtime::test_app::{SharedStore, TestDesk};

#[test]
fn an_app_that_goes_in_circles_cannot_stop_the_start() {
    for circle in [
        "{ cmd.send('files_changed') }",
        "{ cmd.send('files_changed'), cmd.send('files_changed') }",
    ] {
        let store = SharedStore::default();
        let mut desk = TestDesk::with_store(Box::new(store.clone()));
        desk.open("one");
        desk.person("one", "type", json!({ "value": "unsaved words" }));
        let body = format!("if msg.type == 'files_changed' then return m, {circle} end");
        assert!(desk.os.open_app_from_source(claude(), "clock", &agent_app("", &body)).is_err());
        drop(desk);

        let mut desk = TestDesk::with_store(Box::new(store));
        assert_eq!(desk.model("one")["text"], "unsaved words");
        assert!(desk.window("one").find("os.dismiss_error").is_none());
        assert!(desk.window("clock").find("os.dismiss_error").is_some(), "the guilty one shows it");
    }
}

#[test]
fn any_number_of_windows_can_look_at_the_files_at_the_start() {
    let store = SharedStore::default();
    let mut desk = TestDesk::with_store(Box::new(store.clone()));
    let lists = agent_app(
        "'fs_read'",
        "if msg.type == 'files_changed' then
        return m, { cmd.list_dir('.') } end
        if msg.type == 'dir_listed' then m.n = m.n + 1 end",
    );
    for _ in 0..60 {
        desk.os.open_app_from_source(claude(), "clock", &lists).unwrap();
    }
    drop(desk);
    let desk = TestDesk::with_store(Box::new(store));
    assert!(desk.os.windows.iter().all(|window| window.app.state_json()["n"] == 2));
}

#[test]
fn timers_cannot_multiply_without_end() {
    let mut desk = TestDesk::new();
    let double = "return m, { cmd.schedule(0, 'tick'), cmd.schedule(0, 'tick') }";
    desk.os.open_app_from_source(claude(), "clock", &agent_app("", double)).unwrap();
    for _ in 0..12 {
        desk.os.tick();
        assert!(desk.os.store().timers_of("clock").unwrap().len() <= MAX_TIMERS);
    }
    assert!(desk.window("clock").find("os.dismiss_error").is_some());
}

#[test]
fn old_events_are_forgotten() {
    let mut desk = TestDesk::new();
    desk.open("weak");
    for _ in 0..3000 {
        desk.person("weak", "type", json!({ "value": "x" }));
    }
    let kept = desk.os.store().events_since(0).unwrap();
    assert!((2000..2500).contains(&kept.len()), "{}", kept.len());
    assert!(kept.last().unwrap().seq > 3000);
}
