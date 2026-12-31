//! The person's other computers: what may be done from them, second screens, and settings that come along.

use os_core::{Actor, Baggage, Command, Pairing, Space, UiNode};
use serde_json::{Value, json};

use super::claude;
use crate::runtime::test_app::TestDesk;

const EVERYTHING: Baggage = Baggage { look: true, apps: true, files: true };

fn laptop() -> Actor {
    Actor::Device("Laptop".into())
}

/// A desk that knows the device `Laptop`, with the id `L`.
fn desk() -> TestDesk {
    let mut desk = TestDesk::new();
    desk.os.suggest_device_name("Desk").unwrap();
    desk.os.add_device("L", "Laptop").unwrap();
    desk
}

fn shown(windows: &[UiNode]) -> Vec<&str> {
    windows.iter().filter_map(UiNode::id).collect()
}

fn place_of(window: &UiNode) -> [i32; 4] {
    let UiNode::Window { x, y, w, h, .. } = window else { panic!("no window") };
    [*x, *y, *w, *h]
}

/// What the menu of a window's title offers.
fn title_items(window: &UiNode) -> Vec<String> {
    let UiNode::Window { menus, .. } = window else { panic!("no window") };
    let menu = menus.iter().find(|menu| menu.of == os_core::TITLE_MENU);
    menu.map(|menu| menu.items.iter().map(|item| item.id.clone()).collect()).unwrap_or_default()
}

#[test]
fn only_the_person_here_decides_about_devices() {
    let messages = [
        ("os.add_device", json!({})),
        ("os.join_device", json!({ "words": "river otter 42" })),
        ("os.answer_device", json!({ "yes": true })),
        ("os.stop_pairing", json!({})),
        ("os.change_device", json!({ "id": "L", "name": "Mine" })),
        ("os.remove_device", json!({ "id": "L" })),
        ("os.visit", json!({ "id": "L" })),
        ("os.take_from", json!({ "id": "L", "files": true })),
        ("os.save_settings", json!({})),
        ("os.use_settings", json!({})),
    ];
    let mut desk = desk();
    desk.open("one");
    for (msg_type, payload) in messages {
        for actor in [laptop(), Actor::Remote("ana".into()), claude(), Actor::System] {
            let result = desk.send(actor.clone(), "desktop", msg_type, payload.clone());
            assert!(result.is_err(), "{msg_type} from {actor:?}");
        }
        // An app may not do it for somebody else either.
        let command = Command::Send {
            window_id: Some("desktop".into()),
            msg_type: msg_type.into(),
            payload: payload.clone(),
        };
        let run = json!({ "commands": [command] });
        desk.send(laptop(), "one", "run", run).unwrap();
        assert_eq!(desk.os.take_device_wish(), None, "{msg_type}");
    }
    assert_eq!(desk.os.devices()[0].name, "Laptop");
    assert_eq!(desk.read("settings.salmos"), None);
    // The windows of the second screen are theirs to move, but not for guests and agents.
    let screen = json!({ "id": "L" });
    for actor in [Actor::Remote("ana".into()), claude()] {
        assert!(desk.send(actor, "desktop", "os.second_screen", screen.clone()).is_err());
    }
    desk.send(laptop(), "desktop", "os.second_screen", screen).unwrap();
    assert!(desk.os.is_screen("L"));
}

#[test]
fn words_are_not_shown_while_somebody_sees_the_desktop() {
    let mut desk = desk();
    desk.person("desktop", "os.share", json!({ "arg": "viewer" }));
    desk.person("desktop", "os.add_device", json!({}));
    assert!(matches!(desk.os.pairing(), Pairing::Failed { .. }));
    assert_eq!(desk.os.take_device_wish(), None);
}

#[test]
fn devices_have_names_of_their_own_and_are_remembered() {
    let mut desk = desk();
    assert_eq!(desk.os.add_device("M", "Laptop").unwrap().name, "Laptop 2");
    let rename = |id: &str, name: &str| json!({ "id": id, "name": name });
    desk.person("desktop", "os.change_device", rename("M", " Attic\n"));
    desk.person("desktop", "os.change_device", rename("", "Tower"));
    assert!(desk.send(Actor::Human, "desktop", "os.change_device", rename("M", "\n")).is_err());
    assert!(desk.send(Actor::Human, "desktop", "os.change_device", rename("X", "a")).is_err());
    let names = |desk: &TestDesk| -> Vec<_> {
        desk.os.devices().iter().map(|device| device.name.clone()).collect()
    };
    assert_eq!(
        (desk.os.device_name(), names(&desk)),
        ("Tower", vec!["Laptop".into(), "Attic".into()])
    );
    desk.person("desktop", "os.remove_device", json!({ "id": "L" }));
    assert_eq!(names(&desk), ["Attic"]);
}

#[test]
fn a_window_is_on_one_screen_only() {
    let mut desk = desk();
    desk.open("one");
    desk.open("two");
    let place = desk.window("one");
    assert!(title_items(&place).iter().all(|id| !id.starts_with("os.to_screen")));
    desk.person("desktop", "os.second_screen", json!({ "id": "L" }));
    assert!(title_items(&desk.window("one")).contains(&"os.to_screen:L".into()));

    desk.person("one", "os.to_screen", json!({ "arg": "L" }));
    assert_eq!(shown(&desk.os.desktop().windows), ["two"]);
    let there = desk.os.desktop_on("L");
    assert!(shown(&there.windows).contains(&"one") && there.second_screen);
    assert!(there.icons.is_empty() && there.bar.is_some());
    // What the person opens there stays there.
    desk.send(laptop(), "desktop", "os.open", json!({ "app": "weak" })).unwrap();
    assert!(shown(&desk.os.desktop_on("L").windows).contains(&"weak"));
    assert_eq!(shown(&desk.os.desktop().windows), ["two"]);
    // It keeps its windows while the person here goes to a workspace.
    let trip = Space { id: "space:Trip".into(), name: "Trip".into(), ..Space::default() };
    desk.os.spaces.push(trip);
    desk.person("desktop", "os.go_space", json!({ "id": "space:Trip" }));
    assert!(desk.os.desktop().windows.is_empty());
    assert!(shown(&desk.os.desktop_on("L").windows).contains(&"one"));
    desk.person("desktop", "os.go_space", json!({}));

    desk.person("desktop", "os.end_screen", json!({ "id": "L" }));
    assert_eq!(desk.os.desktop().windows.len(), 3);
    assert_eq!(place_of(&place), place_of(&desk.window("one")));
    assert!(desk.send(Actor::Human, "one", "os.to_screen", json!({ "arg": "L" })).is_err());
}

#[test]
fn settings_come_along_without_keys_and_without_replacing_anything() {
    let mut old = desk();
    old.person("desktop", "os.theme", json!({ "arg": "win95" }));
    old.person("desktop", "os.setting", json!({ "key": "clipboard", "value": true }));
    old.write("plan.txt", "the plan");
    old.write("both.txt", "from the old one");
    old.write(".env", "KEY=secret");
    let package = old.os.pack(EVERYTHING);
    let text = serde_json::to_string(&package).unwrap();
    assert!(text.contains("the plan") && !text.contains("KEY=secret"), "{text}");
    let settings = &package.data.as_ref().unwrap()["settings"];
    for private in ["agent", "mode", "scale", "tools", "budget"] {
        assert_eq!(settings[private], Value::Null, "{private}");
    }

    let mut new = TestDesk::new();
    new.write("both.txt", "from the new one");
    new.os.unpack(&package, "Desk");
    assert_eq!(new.os.theme(), "win95");
    assert_eq!(new.read("plan.txt").as_deref(), Some("the plan"));
    assert_eq!(new.read("both.txt").as_deref(), Some("from the new one"));
}

#[test]
fn the_page_about_the_person_goes_to_their_devices_and_into_no_file() {
    let written = |words: &str| {
        let mut desk = desk();
        desk.person("desktop", "os.setting", json!({ "key": "about_you", "value": words }));
        desk
    };
    let mut old = written("I am Ana");
    let package = old.os.pack(EVERYTHING);
    let mut new = TestDesk::new();
    new.os.unpack(&package, "Desk");
    assert_eq!(new.os.settings.about_you, "I am Ana");
    let mut other = written("I am at work here");
    other.os.unpack(&package, "Desk");
    assert_eq!(other.os.settings.about_you, "I am at work here");

    old.person("desktop", "os.save_settings", json!({}));
    let file = old.read("settings.salmos").unwrap();
    assert!(!file.contains("I am Ana"), "{file}");
    // Somebody else can write a file by hand.
    let mut new = TestDesk::new();
    new.write("mine.salmos", &package.to_file().unwrap());
    new.person("desktop", "os.use_settings", json!({ "path": "mine.salmos" }));
    assert_eq!(new.os.settings.about_you, "");
}

#[test]
fn settings_go_through_a_file_too() {
    let mut old = desk();
    old.person("desktop", "os.theme", json!({ "arg": "win95" }));
    old.person("desktop", "os.save_settings", json!({}));
    let file = old.read("settings.salmos").unwrap();

    let mut new = TestDesk::new();
    assert!(new.send(Actor::Human, "desktop", "os.use_settings", json!({})).is_err());
    new.write("mine.salmos", &file);
    new.person("desktop", "os.use_settings", json!({ "path": "mine.salmos" }));
    assert_eq!(new.os.theme(), "win95");
    let app = r#"{ "id": "x", "name": "X", "version": "1.0.0", "kind": "app" }"#;
    new.write("app.salmos", app);
    let app = json!({ "path": "app.salmos" });
    assert!(new.send(Actor::Human, "desktop", "os.use_settings", app).is_err());
}
