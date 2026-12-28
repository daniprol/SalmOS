//! Changes of an agent to an installed app, and what the person can do with them.

use os_core::{Actor, EventStore, MenuItem, Source, TITLE_MENU, UiNode};
use serde_json::{Value, json};

use crate::harness::agent;
use crate::runtime::test_app::{SharedStore, TestDesk};

const COUNT: &str = "local old = view
function view(m, default)
  local window = old(m, default)
  table.insert(window.children, Button { id = 'count', label = 'Count' })
  return window
end";

/// What the menu offers for a change that is not kept.
const ALL: [&str; 3] = ["os.show_changes", "os.keep_changes", "os.remove_changes"];

/// The app `pad`, which an agent changed.
fn changed_pad(store: &SharedStore) -> TestDesk {
    let mut desk = TestDesk::with_store(Box::new(store.clone()));
    desk.open("pad");
    desk.os.patch_app(agent(), "pad", COUNT).unwrap();
    assert!(has_count(&mut desk, "pad"));
    desk
}

fn has_count(desk: &mut TestDesk, window: &str) -> bool {
    desk.window(window).find("count").is_some()
}

/// Opens a new window of the app `pad`, and tells its id.
fn opens_pad(desk: &mut TestDesk) -> String {
    desk.open("pad");
    desk.os.windows.front().unwrap().id.clone()
}

fn person_does(desk: &mut TestDesk, msg_type: &str) {
    desk.person("pad", msg_type, json!({}));
}

/// What a right click on the title offers about changes.
fn offers(desk: &mut TestDesk, window: &str) -> Vec<String> {
    let UiNode::Window { menus, .. } = desk.window(window) else { panic!("not a window") };
    let of_title = menus.into_iter().filter(|menu| menu.of == TITLE_MENU);
    let ids = of_title.flat_map(|menu| menu.items).map(|item: MenuItem| item.id);
    ids.filter(|id| id.ends_with("_changes")).collect()
}

/// What the mark in the title says.
fn mark(desk: &mut TestDesk, window: &str) -> Option<String> {
    desk.os.desktop().changed.get(window).cloned()
}

#[test]
fn a_change_that_is_not_kept_is_gone_with_its_window() {
    let mut desk = changed_pad(&SharedStore::default());
    let words = "Changed by the agent. The change goes away when the window closes";
    assert_eq!(mark(&mut desk, "pad").as_deref(), Some(words));
    assert_eq!(offers(&mut desk, "pad"), ALL);
    person_does(&mut desk, "os.close");
    let again = opens_pad(&mut desk);
    assert!(!has_count(&mut desk, &again));
    assert!(mark(&mut desk, &again).is_none() && offers(&mut desk, &again).is_empty());
}

#[test]
fn a_kept_change_is_there_in_each_new_window_also_after_a_restart() {
    let store = SharedStore::default();
    let mut desk = changed_pad(&store);
    desk.person("pad", "body", json!({ "value": "tea" }));
    person_does(&mut desk, "os.keep_changes");
    let words = "Changed by the agent. It opens like this each time";
    assert_eq!(mark(&mut desk, "pad").as_deref(), Some(words));
    assert_eq!(offers(&mut desk, "pad"), ["os.show_changes", "os.remove_changes"]);
    assert_eq!(desk.model("pad")["body"], "tea");
    person_does(&mut desk, "os.close");
    drop(desk);

    let mut later = TestDesk::with_store(Box::new(store));
    let again = opens_pad(&mut later);
    assert!(has_count(&mut later, &again));
    assert_eq!(later.model(&again)["body"], "", "the code is kept, not the data");
    assert_eq!(mark(&mut later, &again).as_deref(), Some(words));
}

#[test]
fn one_more_change_can_be_kept_too() {
    let mut desk = changed_pad(&SharedStore::default());
    person_does(&mut desk, "os.keep_changes");
    desk.os.patch_app(agent(), "pad", &COUNT.replace("'count'", "'more'")).unwrap();
    assert_eq!(offers(&mut desk, "pad"), ALL);
    let other = opens_pad(&mut desk);
    assert!(desk.window(&other).find("more").is_none());
    person_does(&mut desk, "os.keep_changes");
    let third = opens_pad(&mut desk);
    assert!(desk.window(&third).find("more").is_some() && has_count(&mut desk, &third));
}

#[test]
fn the_original_app_comes_back_and_keeps_the_data() {
    let mut desk = changed_pad(&SharedStore::default());
    desk.person("pad", "body", json!({ "value": "tea" }));
    person_does(&mut desk, "os.keep_changes");
    person_does(&mut desk, "os.remove_changes");
    assert!(!has_count(&mut desk, "pad") && desk.model("pad")["body"] == "tea");
    assert!(mark(&mut desk, "pad").is_none() && offers(&mut desk, "pad").is_empty());
    let again = opens_pad(&mut desk);
    assert!(!has_count(&mut desk, &again));
}

#[test]
fn keeping_and_removing_are_one_step_each_for_undo() {
    let mut desk = changed_pad(&SharedStore::default());
    person_does(&mut desk, "os.keep_changes");
    person_does(&mut desk, "os.remove_changes");
    let step = |desk: &mut TestDesk, msg_type: &str| {
        desk.person("desktop", msg_type, json!({}));
        (has_count(desk, "pad"), offers(desk, "pad").len())
    };
    // The button, and whether it is kept: a changed app offers all three, a kept one not Keep.
    assert_eq!(step(&mut desk, "os.undo"), (true, 2), "it is kept again");
    assert_eq!(step(&mut desk, "os.undo"), (true, 3), "it is not kept yet");
    assert_eq!(step(&mut desk, "os.undo"), (false, 0), "the agent has changed nothing");
    assert_eq!(step(&mut desk, "os.redo"), (true, 3));
    assert_eq!(step(&mut desk, "os.redo"), (true, 2));
    assert_eq!(step(&mut desk, "os.redo"), (false, 0));
}

#[test]
fn a_kept_change_that_does_not_work_any_more_leaves_the_original_app() {
    for broken in ["this is not Lua", "function view(m) error('no') end"] {
        let mut store = SharedStore::default();
        store.set_value("kept_changes", &json!({ "pad": [broken] })).unwrap();
        let mut desk = TestDesk::with_store(Box::new(store));
        desk.open("pad");
        let error = desk.os.windows.get("pad").unwrap().error.clone().unwrap();
        assert!(error.starts_with("The changes that you keep in Pad don't work: "), "{error}");
        assert!(desk.window("pad").find("body").is_some());
        assert_eq!(offers(&mut desk, "pad"), ["os.remove_changes"]);
        person_does(&mut desk, "os.remove_changes");
        assert_eq!(desk.os.windows.get("pad").unwrap().error, None);
        let again = opens_pad(&mut desk);
        assert_eq!(desk.os.windows.get(&again).unwrap().error, None);
    }
}

#[test]
fn a_kept_change_brings_the_mark_of_what_the_agent_had_read() {
    let mut desk = changed_pad(&SharedStore::default());
    desk.os.mark_window("pad", &[Source::input("")]);
    person_does(&mut desk, "os.keep_changes");
    person_does(&mut desk, "os.close");
    let again = opens_pad(&mut desk);
    assert!(!desk.os.foreign_in(&again).is_empty());
}

#[test]
fn a_window_with_a_kept_change_asks_like_a_changed_one() {
    let mut desk = changed_pad(&SharedStore::default());
    person_does(&mut desk, "os.keep_changes");
    person_does(&mut desk, "os.close");
    let again = opens_pad(&mut desk);
    desk.write("a.txt", "keep me");
    desk.person(&again, "trash", json!({}));
    assert!(desk.question().is_some());
    assert_eq!(desk.read("a.txt").as_deref(), Some("keep me"));
}

#[test]
fn an_agent_can_not_keep_what_it_changed() {
    let mut desk = changed_pad(&SharedStore::default());
    for msg_type in ["os.keep_changes", "os.remove_changes"] {
        assert!(desk.send(agent(), "pad", msg_type, json!({})).is_err(), "{msg_type}");
        let guest = Actor::Remote("dani".into());
        assert!(desk.send(guest, "pad", msg_type, json!({})).is_err(), "{msg_type}");
    }
    assert_eq!(offers(&mut desk, "pad"), ALL, "nothing has changed");
}

#[test]
fn only_a_changed_installed_app_has_the_mark_and_the_items() {
    let mut desk = TestDesk::new();
    desk.open("one");
    let source = "app = { title = 'Tea' }
        function init() return {} end
        function update(m) return m end
        function view() return Window('Tea', { Text('hi') }) end";
    let made = desk.os.open_app_from_source(agent(), "tea", source).unwrap();
    desk.os.patch_app(agent(), &made, "").unwrap();
    assert!(desk.os.desktop().changed.is_empty(), "an app of an agent goes into the drawer");
    for window in ["one", made.as_str()] {
        assert!(offers(&mut desk, window).is_empty(), "{window}");
        for msg_type in ["os.keep_changes", "os.remove_changes"] {
            let answer = desk.send(Actor::Human, window, msg_type, Value::Null);
            assert!(answer.unwrap_err().to_string().contains("there is no change to"), "{window}");
        }
    }
}
