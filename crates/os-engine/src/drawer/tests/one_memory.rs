//! One window keeps the memory of an app, and nothing that happens to windows loses what is in it.

use os_core::BuildState;
use serde_json::{Value, json};

use super::memory::TRIPS;
use crate::builds::Report;
use crate::builds::checks::check_app;
use crate::drawer::Memory;
use crate::harness::agent;
use crate::runtime::test_app::TestDesk;

impl TestDesk {
    fn trips_after_opening(&mut self) -> Value {
        self.open("trips");
        self.front()["trips"].clone()
    }

    fn windows(&self) -> usize {
        self.os.windows.iter().count()
    }

    /// Finishes a new version of the app and installs it.
    fn install_new_version(&mut self, code: &str) {
        let id = self.os.start_build("", "Better", Some("trips")).unwrap();
        self.os.write_build_file(&id, "main.lua", code).unwrap();
        let project = self.os.builds.get(&id).unwrap();
        let (version, files) = (project.build.version, project.files.clone());
        let report = check_app(&id, &files, &self.folder.path().join("check"), None);
        self.os.take_report(&id, version, Report { problems: Vec::new(), ..report });
        self.os.set_build_state(&id, BuildState::Ready).unwrap();
        self.person("desktop", "os.install_build", json!({ "build": id, "version": version }));
    }
}

/// An agent can read the code of an app.
#[test]
fn a_window_of_an_agent_with_the_same_code_has_no_memory() {
    let mut desk = TestDesk::with_trips(&["Rome", "Oslo"]);
    desk.close("trips");
    let window = desk.os.open_app_from_source(agent(), "trips", TRIPS).unwrap();
    assert_eq!(desk.model(&window)["trips"], json!([]));
    desk.person(&window, "os.save_app", json!({}));
    desk.add(&window, "Nowhere");
    assert_eq!(desk.memory(), Some(json!({ "trips": ["Rome", "Oslo"] })));
    assert_eq!(desk.trips_after_opening(), json!(["Rome", "Oslo"]));
}

#[test]
fn undo_of_a_close_does_not_take_the_memory_from_the_new_window() {
    let mut desk = TestDesk::with_trips(&["Rome"]);
    desk.close("trips");
    desk.open("trips");
    let second = desk.os.windows.iter().last().unwrap().id.clone();
    desk.person("desktop", "os.undo", json!({}));
    assert_eq!(desk.windows(), 2);
    desk.person(&second, "os.focus", json!({}));
    desk.add(&second, "Oslo");
    desk.close(&second);
    assert_eq!(desk.memory(), Some(json!({ "trips": ["Rome", "Oslo"] })));
}

#[test]
fn a_new_version_takes_the_place_of_the_open_window() {
    let mut desk = TestDesk::with_trips(&["Rome"]);
    desk.install_new_version(&TRIPS.replace(" trips\"", " journeys\""));
    assert_eq!(desk.windows(), 0);
    assert_eq!(desk.trips_after_opening(), json!(["Rome"]));
    let id = desk.os.windows.iter().last().unwrap().id.clone();
    desk.add(&id, "Oslo");
    desk.close(&id);
    assert_eq!(desk.trips_after_opening(), json!(["Rome", "Oslo"]));
}

#[test]
fn undo_of_a_new_version_brings_the_old_window_back() {
    let mut desk = TestDesk::with_trips(&["Rome"]);
    desk.install_new_version(&TRIPS.replace(" trips\"", " journeys\""));
    desk.person("desktop", "os.undo", json!({}));
    assert_eq!(desk.os.drawer.code("trips"), Some(TRIPS));
    desk.add("trips", "Oslo");
    desk.close("trips");
    assert_eq!(desk.memory(), Some(json!({ "trips": ["Rome", "Oslo"] })));
}

#[test]
fn a_window_that_an_agent_changes_keeps_the_memory() {
    let mut desk = TestDesk::new();
    let window = desk.os.open_app_from_source(agent(), "My Trips", TRIPS).unwrap();
    desk.person(&window, "os.save_app", json!({}));
    desk.os.patch_app(agent(), &window, "local x = 1").unwrap();
    desk.add(&window, "Rome");
    desk.open("my-trips");
    assert_eq!(desk.windows(), 1);
    desk.close(&window);
    desk.open("my-trips");
    assert_eq!(desk.front()["trips"], json!(["Rome"]));
}

/// The slider in History goes back and forth.
#[test]
fn travelling_there_and_back_loses_nothing() {
    let mut desk = TestDesk::with_trips(&["Rome"]);
    desk.close("trips");
    let end = desk.os.system_info().position;
    desk.person("desktop", "os.travel", json!({ "position": 2 }));
    desk.person("desktop", "os.travel", json!({ "position": end }));
    assert_eq!(desk.trips_after_opening(), json!(["Rome"]));
}

#[test]
fn what_an_app_does_while_it_closes_is_remembered() {
    let draft =
        "  if msg.type == \"closing\" then table.insert(m.trips, \"draft\") end\n  return m\n";
    let code = TRIPS.replace("app = {", "app = { messages = { \"closing\" },");
    let code = code.replace("  return m\n", draft);
    let mut desk = TestDesk::new();
    let window = desk.os.open_app_from_source(agent(), "trips", &code).unwrap();
    desk.person(&window, "os.save_app", json!({}));
    desk.close(&window);
    assert_eq!(desk.trips_after_opening(), json!(["draft"]));
}

/// So that the person can go back to the old version.
#[test]
fn a_version_with_other_fields_leaves_the_old_ones_alone() {
    let mut desk = TestDesk::with_trips(&["Rome"]);
    desk.close("trips");
    let new = TRIPS.replace("remember = { \"trips\" }", "remember = { \"open\" }");
    desk.os.drawer.put("trips", Some(&new)).unwrap();
    assert_eq!(desk.trips_after_opening(), json!([]));
    let window = desk.os.windows.iter().last().unwrap().id.clone();
    desk.close(&window);
    desk.os.drawer.put("trips", Some(TRIPS)).unwrap();
    assert_eq!(desk.trips_after_opening(), json!(["Rome"]));
}

/// As after a restart: the window is there already, and nobody has read the file.
#[test]
fn a_window_says_when_its_memory_cannot_be_read() {
    let mut desk = TestDesk::with_trips(&["Rome"]);
    let path = desk.folder.path().join("drawer/memory/trips.json");
    std::fs::write(&path, "{ half").unwrap();
    desk.os.memory = Memory::open(&desk.folder.path().join("drawer"));
    desk.open("one");
    desk.add("trips", "Oslo");
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "{ half");
    let error = desk.os.windows.get("trips").unwrap().error.clone();
    assert!(error.unwrap().contains("trips.json"));
}
