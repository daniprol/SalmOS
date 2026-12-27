//! What apps remember from one window to the next.

use serde_json::{Value, json};

use crate::harness::agent;
use crate::runtime::test_app::{TestDesk, lua_file};

/// Remembers its trips, and not which one is open.
pub(super) const TRIPS: &str = r#"
app = { title = "Trips", remember = { "trips" } }
function init() return { trips = {}, open = 0 } end
function update(m, msg)
  if msg.type == "add" then table.insert(m.trips, msg.value) m.open = #m.trips end
  return m
end
function view(m) return Window("Trips", { Text(#m.trips .. " trips"), Input("add", "") }) end
"#;

impl TestDesk {
    /// The app is in the drawer, and its window is open.
    pub(super) fn with_trips(places: &[&str]) -> TestDesk {
        let mut desk = TestDesk::new();
        let window = desk.os.open_app_from_source(agent(), "trips", TRIPS).unwrap();
        desk.person(&window, "os.save_app", json!({}));
        places.iter().for_each(|place| desk.add("trips", place));
        desk
    }

    pub(super) fn add(&mut self, window: &str, place: &str) {
        self.person(window, "add", json!({ "value": place }));
    }

    pub(super) fn close(&mut self, window: &str) {
        self.person(window, "os.close", json!({}));
    }

    pub(super) fn front(&self) -> Value {
        self.model(&self.os.windows.iter().last().unwrap().id)
    }

    pub(super) fn memory(&self) -> Option<Value> {
        let path = self.folder.path().join("drawer/memory/trips.json");
        std::fs::read_to_string(path).ok().map(|text| serde_json::from_str(&text).unwrap())
    }
}

#[test]
fn a_new_window_has_what_the_app_remembers_and_nobody_is_asked() {
    let mut desk = TestDesk::with_trips(&["Rome", "Oslo"]);
    assert_eq!(desk.question(), None);
    assert_eq!(desk.memory(), Some(json!({ "trips": ["Rome", "Oslo"] })));
    desk.close("trips");
    desk.open("trips");
    assert_eq!(desk.front(), json!({ "trips": ["Rome", "Oslo"], "open": 0 }));
}

#[test]
fn what_the_app_has_dropped_does_not_come_back() {
    let code = r#"
app = { title = "Pick", remember = { "picked", "note" } }
function init() return { picked = nil, note = "none" } end
function update(m, msg) if msg.type == "pick" then m.picked = msg.value end return m end
function view(m) return Window("Pick", { Input("pick", m.picked or "") }) end
"#;
    let mut desk = TestDesk::new();
    let window = desk.os.open_app_from_source(agent(), "trips", code).unwrap();
    desk.person(&window, "os.save_app", json!({}));
    desk.person("trips", "pick", json!({ "value": "Rome" }));
    assert_eq!(desk.memory(), Some(json!({ "picked": "Rome", "note": "none" })));
    desk.person("trips", "pick", json!({}));
    assert_eq!(desk.memory(), Some(json!({ "note": "none" })));
    desk.close("trips");
    desk.open("trips");
    assert_eq!(desk.front(), json!({ "note": "none" }));
}

#[test]
fn an_app_with_a_memory_has_only_one_window() {
    let mut desk = TestDesk::with_trips(&["Rome"]);
    desk.open("trips");
    assert_eq!(desk.os.windows.iter().count(), 1);
}

/// The window in which the agent made the app has another name than the app in the drawer.
#[test]
fn the_window_of_a_new_app_is_the_one_that_remembers() {
    let mut desk = TestDesk::new();
    let window = desk.os.open_app_from_source(agent(), "My Trips", TRIPS).unwrap();
    desk.add(&window, "Rome");
    assert!(!desk.folder.path().join("drawer").exists(), "nobody kept this app");
    desk.person(&window, "os.save_app", json!({}));
    desk.open("my-trips");
    assert_eq!(desk.os.windows.iter().count(), 1);
    desk.close(&window);
    desk.open("my-trips");
    assert_eq!(desk.front()["trips"], json!(["Rome"]));
}

#[test]
fn undo_goes_for_the_memory_too() {
    let mut desk = TestDesk::with_trips(&["Rome", "Oslo"]);
    desk.person("desktop", "os.undo", json!({}));
    // Typing into one input is one step.
    assert_eq!(desk.memory(), Some(json!({ "trips": [] })));
}

#[test]
fn an_app_that_is_not_in_the_drawer_remembers_nothing() {
    let mut desk = TestDesk::with_trips(&["Rome"]);
    // Another app with the same name, that wants to read or replace what the first one has.
    let code = TRIPS.replace("Trips\",", "Other trips\",");
    let window = desk.os.open_app_from_source(agent(), "trips", &code).unwrap();
    assert_eq!(desk.model(&window)["trips"], json!([]));
    desk.add(&window, "Nowhere");
    assert_eq!(desk.memory(), Some(json!({ "trips": ["Rome"] })));
}

#[test]
fn the_memory_of_a_removed_app_waits_for_it_and_for_nobody_else() {
    let mut desk = TestDesk::with_trips(&["Rome"]);
    desk.close("trips");
    desk.person("desktop", "os.remove_app", json!({ "app": "trips" }));
    let other = TRIPS.replace("Trips", "Other trips");
    desk.person("desktop", "os.import_app", lua_file("Trips", &other));
    assert_eq!(desk.os.app_ids().last().unwrap(), "trips-2");
    desk.person("desktop", "os.undo", json!({}));
    desk.person("desktop", "os.undo", json!({}));
    desk.open("trips");
    assert_eq!(desk.front()["trips"], json!(["Rome"]));
}

#[test]
fn a_memory_that_cannot_be_read_is_never_replaced() {
    let mut desk = TestDesk::with_trips(&[]);
    desk.close("trips");
    let path = desk.folder.path().join("drawer/memory/trips.json");
    std::fs::write(&path, "{ half").unwrap();
    // As after a restart.
    desk.os.memory = crate::drawer::Memory::open(&desk.folder.path().join("drawer"));
    let error = desk.send(os_core::Actor::Human, "desktop", "os.open", json!({ "app": "trips" }));
    assert!(error.unwrap_err().to_string().contains("trips.json"));
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "{ half");
}
