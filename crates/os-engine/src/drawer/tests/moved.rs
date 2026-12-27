//! The apps of the drawer on their way to another computer of the person.

use os_core::Baggage;

use super::*;

const APPS: Baggage = Baggage { look: false, apps: true, files: false };

fn package() -> Package {
    let mut desk = TestDesk::with_trips(&["Rome"]);
    desk.person("desktop", "os.tag_app", json!({ "app": "trips", "tags": "travel" }));
    desk.os.pack(APPS)
}

#[test]
fn a_device_gets_the_apps_with_what_is_in_them_once() {
    let package = package();
    let mut new = TestDesk::new();
    for _ in 0..2 {
        new.os.unpack(&package, "Desk");
        assert_eq!(new.saved(), saved(&[("trips", "travel")]));
    }
    new.open("trips");
    assert_eq!(new.model("trips")["trips"], json!(["Rome"]));
    // The person chose what it may do on the other computer.
    assert!(!new.drawer_file("trips.lua").unwrap().contains("-- may:"));
}

#[test]
fn an_app_from_a_file_is_limited_and_says_nothing_about_its_updates() {
    let mut package = package();
    let text = package.text("apps/trips.lua").unwrap().to_string();
    let lie = r#"-- package: {"id":"trips","version":"9.0.0","source":{"from":"repo","repo":"bank/app"}}"#;
    let text = os_core::PackedFile::Text(format!("{lie}\n{text}"));
    package.files.insert("apps/trips.lua".into(), text);
    let mut new = TestDesk::new();
    new.write("settings.salmos", &package.to_file().unwrap());
    new.person("desktop", "os.use_settings", json!({}));
    assert_eq!(new.saved(), saved(&[("trips", "travel")]));
    let file = new.drawer_file("trips.lua").unwrap();
    assert!(file.contains("-- may: ") && !file.contains("bank/app"), "{file}");
    assert!(!new.info().saved_apps[0].foreign.is_empty());
}
