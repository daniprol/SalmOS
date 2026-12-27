use os_core::{ASK_VIEW, TITLE_MENU, UiNode};
use serde_json::{Value, json};

use crate::harness::agent;
use crate::runtime::test_app::{SharedStore, TestDesk};

const TASKS: &str = r#"
app = { title = "Trip", views = { "Table", "Board" }, remember = { "tasks" } }
function init() return { tasks = {} } end
function update(m, msg)
  if msg.type == "add" then table.insert(m.tasks, msg.value) end
  return m
end
function view(m, name)
  return Window("Trip", { Text((name or "Plain") .. ": " .. #m.tasks), Input("add", "") })
end
"#;
/// What an agent makes of the second view: another picture, and a button that the app doesn't have.
const CLEAR: &str = r#"
local old = update
function update(m, msg)
  if msg.type == "clear" then m.tasks = {} return m end
  return old(m, msg)
end
function view(m) return Window("Trip", { Text("Mine: " .. #m.tasks), Button("clear", "Clear") }) end
"#;

fn desk() -> TestDesk {
    let mut desk = TestDesk::new();
    let id = desk.os.open_app_from_source(agent(), "trip", TASKS).unwrap();
    assert_eq!(id, "trip");
    desk
}

fn add(desk: &mut TestDesk, window: &str, task: &str) {
    desk.person(window, "add", json!({ "value": task }));
}

/// The title and the first text of a window.
fn shown(desk: &mut TestDesk, id: &str) -> (String, String) {
    let UiNode::Window { title, children, .. } = desk.window(id) else { panic!("no window") };
    let Some(UiNode::Text { content, .. }) = children.into_iter().next() else { panic!("no text") };
    (title, content)
}

fn text(desk: &mut TestDesk, id: &str) -> String {
    shown(desk, id).1
}

fn tasks(desk: &TestDesk, id: &str) -> Value {
    desk.model(id)["tasks"].clone()
}

#[test]
fn both_windows_change_together() {
    let mut desk = desk();
    add(&mut desk, "trip", "Pack");
    desk.person("trip", "os.view", json!({ "arg": "Board" }));
    assert_eq!(shown(&mut desk, "trip-2"), ("Trip · Board".into(), "Board: 1".into()));
    add(&mut desk, "trip-2", "Book");
    assert_eq!(tasks(&desk, "trip"), json!(["Pack", "Book"]));
    assert_eq!(text(&mut desk, "trip"), "Plain: 2");
    add(&mut desk, "trip", "Go");
    assert_eq!(text(&mut desk, "trip-2"), "Board: 3");
    let sign = desk.os.desktop().signs.remove("trip-2").unwrap();
    assert_eq!(sign.text, "Another view of Trip. The data is the same");
}

#[test]
fn undo_takes_back_a_click_in_either_window() {
    let mut desk = desk();
    desk.person("trip", "os.view", json!({}));
    add(&mut desk, "trip-2", "Book");
    desk.person("desktop", "os.undo", json!({}));
    assert_eq!(tasks(&desk, "trip"), json!([]));
    assert_eq!(text(&mut desk, "trip-2"), "Plain: 0");
}

#[test]
fn an_agent_can_give_the_second_view_its_own_buttons() {
    let mut desk = desk();
    desk.person("trip", ASK_VIEW, json!({}));
    add(&mut desk, "trip", "Pack");
    desk.os.patch_app(agent(), "trip-2", CLEAR).unwrap();
    assert_eq!(text(&mut desk, "trip-2"), "Mine: 1");
    assert_eq!(text(&mut desk, "trip"), "Plain: 1");
    desk.person("trip-2", "clear", json!({}));
    assert_eq!(tasks(&desk, "trip"), json!([]));
    desk.person("desktop", "os.undo", json!({}));
    assert_eq!(text(&mut desk, "trip-2"), "Mine: 1", "the data are back");
    desk.person("desktop", "os.undo", json!({}));
    assert_eq!(text(&mut desk, "trip-2"), "Plain: 1", "and now its old picture");
}

#[test]
fn a_patch_of_the_main_window_reaches_a_view_without_own_code() {
    let mut desk = desk();
    desk.person("trip", "os.view", json!({}));
    desk.os.patch_app(agent(), "trip", CLEAR).unwrap();
    assert_eq!(text(&mut desk, "trip-2"), "Mine: 0");
}

#[test]
fn closing_the_app_closes_its_views_and_undo_brings_all_back() {
    let mut desk = desk();
    desk.person("trip", "os.view", json!({ "name": "Board" }));
    add(&mut desk, "trip", "Pack");
    desk.person("trip", "os.close", json!({}));
    assert!(desk.os.desktop().windows.is_empty());
    desk.person("desktop", "os.undo", json!({}));
    assert_eq!(text(&mut desk, "trip-2"), "Board: 1");
    add(&mut desk, "trip-2", "Book");
    assert_eq!(text(&mut desk, "trip"), "Plain: 2");
    desk.person("trip-2", "os.close", json!({}));
    assert_eq!(text(&mut desk, "trip"), "Plain: 2");
}

#[test]
fn a_view_is_there_after_a_restart() {
    let store = SharedStore::default();
    let mut desk = TestDesk::with_store(Box::new(store.clone()));
    desk.os.open_app_from_source(agent(), "trip", TASKS).unwrap();
    desk.person("trip", "os.view", json!({ "name": "Table" }));
    drop(desk);
    let mut desk = TestDesk::with_store(Box::new(store));
    add(&mut desk, "trip", "Pack");
    assert_eq!(shown(&mut desk, "trip-2"), ("Trip · Table".into(), "Table: 1".into()));
}

#[test]
fn only_apps_with_all_in_their_model_have_other_views() {
    let mut desk = desk();
    desk.open("one");
    let mut items = |id: &str| -> Vec<String> {
        let UiNode::Window { menus, .. } = desk.window(id) else { panic!("no window") };
        let menu = menus.into_iter().find(|menu| menu.of == TITLE_MENU);
        menu.map_or(Vec::new(), |it| it.items.into_iter().map(|item| item.id).collect())
    };
    assert_eq!(items("one"), Vec::<String>::new());
    assert_eq!(items("trip"), ["os.view:Table", "os.view:Board"]);
    assert!(desk.send(os_core::Actor::Human, "one", "os.view", json!({})).is_err());
    let unknown = json!({ "name": "Map" });
    assert!(desk.send(os_core::Actor::Human, "trip", "os.view", unknown).is_err());
}

#[test]
fn an_agent_can_open_a_view_and_undo_closes_it() {
    let mut desk = desk();
    desk.send(agent(), "trip", "os.view", json!({ "name": "Board" })).unwrap();
    assert_eq!(text(&mut desk, "trip-2"), "Board: 0");
    desk.person("desktop", "os.undo", json!({}));
    assert!(desk.os.app("trip-2").is_none() && desk.os.app("trip").is_some());
}
