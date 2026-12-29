//! New versions of apps, from finding them to taking them, only through what is on the screen.

use std::sync::Mutex;

use os_core::Package;

use super::*;
use crate::harness::agent;
use crate::wasm::tests::{counter, in_package};

const REPO: &str = "ana/water";

/// The app as its author publishes it, with one line of code that can change.
fn water(version: &str, may: &[&str], line: &str) -> Package {
    let code = format!(
        "app = {{ title = 'Water', capabilities = {{ 'fs_read', 'fs_write', 'shell' }},
            folders = {{ 'Water' }}, sites = {{ 'a.example' }}, remember = {{ 'glasses' }} }}
        function init() return {{ glasses = 0 }} end
        function update(m, msg) m.glasses = m.glasses + 1 end
        function view(m) return Window('Water', {{ Text(m.glasses .. ' {line}'), Button('drink', 'Drink') }}) end"
    );
    let package = json!({
        "id": "water", "name": "Water", "version": version, "news": format!("The words are {line}"),
        "may": may, "files": { "app.lua": code },
    });
    Package::read(&package.to_string()).unwrap()
}

/// The person has version 1.0, and the author can publish another one.
fn desk_with_water() -> (Desk, Arc<Mutex<Package>>) {
    let first = water("1.0", &["fs_read", "folder:Water"], "glasses");
    let published = Arc::new(Mutex::new(first));
    let mut desk = desk(&[]);
    let newest = published.clone();
    desk.os.package_reader = Some(Arc::new(move |address| {
        assert_eq!(address, REPO);
        let source = PackageSource::Repo {
            repo: REPO.into(),
            commit: "01".into(),
            is_fixed: false,
            fingerprint: String::new(),
        };
        Ok((newest.lock().unwrap().clone(), source))
    }));
    desk.open("drawer");
    desk.act("drawer", "find", Interaction::Submit(REPO.into()));
    settle(&mut desk);
    desk.click("drawer", "get");
    desk.click("drawer", "open");
    desk.click("water", "drink");
    (desk, published)
}

fn settle(desk: &mut Desk) {
    assert!(desk.os.run_until_idle(Duration::from_secs(20)));
}

impl Desk {
    fn open_updates(&mut self) -> Vec<String> {
        self.choose("drawer", "shelf", "Updates");
        settle(self);
        let has_some = self.window("drawer").find("pick").is_some();
        if has_some { self.items("drawer", "pick") } else { Vec::new() }
    }

    fn may(&mut self) -> Vec<String> {
        self.os.system_info().saved_apps.remove(0).may.words()
    }
}

#[test]
fn an_update_shows_what_is_new_and_keeps_the_data() {
    let (mut desk, published) = desk_with_water();
    assert!(desk.open_updates().is_empty());
    assert!(desk.text("drawer").contains("Everything is up to date"));

    *published.lock().unwrap() = water("1.1", &["fs_read", "folder:Water"], "cups");
    assert_eq!(desk.open_updates(), ["Water, 1.0 → 1.1"]);
    let shown = desk.text("drawer");
    for part in ["from github.com/ana/water", "The words are cups", "What changed in the code"] {
        assert!(shown.contains(part), "{part}: {shown}");
    }
    assert!(!shown.contains("It wants more"), "{shown}");
    assert!(desk.text("water").contains("1 glasses"), "nothing happens by itself");
    desk.click("drawer", "update");
    settle(&mut desk);
    assert!(desk.text("water").contains("1 cups"), "the open window goes on");
    assert!(desk.text("drawer").contains("Everything is up to date"));

    desk.os("os.undo", json!({}));
    assert!(desk.text("water").contains("1 glasses"));
    assert_eq!(desk.open_updates(), ["Water, 1.0 → 1.1"]);
}

#[test]
fn an_update_that_wants_more_says_so_and_does_not_give_back_what_was_taken() {
    let (mut desk, published) = desk_with_water();
    let may = json!(["folder:Water"]);
    desk.os("os.limit_app", json!({ "app": "water", "may": may }));
    let wants = ["fs_read", "fs_write", "folder:Water", "site:a.example"];
    *published.lock().unwrap() = water("2.0", &wants, "cups");
    desk.open_updates();
    let shown = desk.text("drawer");
    for part in [
        "It wants more than before",
        "Update and allow this",
        "Until now: Read files, only in Water",
        "Get data from a website",
        "not at all",
    ] {
        assert!(shown.contains(part), "{part}: {shown}");
    }
    desk.click("drawer", "update");
    assert_eq!(desk.may(), ["fs_write", "folder:Water", "site:a.example"], "reading stays away");
}

#[test]
fn a_skipped_version_does_not_come_again_but_the_next_one_does() {
    let (mut desk, published) = desk_with_water();
    let may = ["fs_read", "folder:Water"];
    *published.lock().unwrap() = water("1.1", &may, "cups");
    desk.open_updates();
    desk.click("drawer", "skip");
    assert!(desk.open_updates().is_empty());
    *published.lock().unwrap() = water("1.2", &may, "mugs");
    assert_eq!(desk.open_updates(), ["Water, 1.0 → 1.2"]);
}

#[test]
fn a_new_version_can_be_a_compiled_program() {
    let (mut desk, published) = desk_with_water();
    for (now, version) in [("1.0", "2.0"), ("2.0", "3.0")] {
        // The two programs are different ones.
        let program = counter(json!(["fs_write", version]), json!([]));
        let package = Package::read(&in_package(&program)).unwrap();
        *published.lock().unwrap() = Package { version: version.into(), ..package };
        assert!(desk.open_updates()[0].ends_with(&format!("{now} → {version}")));
        let shown = desk.text("drawer");
        assert!(shown.contains("nobody can see what changed in it"), "{shown}");
        assert_eq!(shown.contains("Until now: not at all"), version == "2.0", "{shown}");
        desk.click("drawer", "update");
        assert_eq!(desk.may(), ["fs_write"]);
        assert!(desk.window("water").find("add:1").is_some(), "the open window goes on");
    }
}

#[test]
fn only_the_person_updates_and_only_from_the_same_place() {
    let (mut desk, _) = desk_with_water();
    let package = water("9", &["shell"], "cups");
    let mut payload = json!({
        "app": "water", "package": package, "version": "9",
        "source": PackageSource::Repo { repo: REPO.into(), commit: "02".into(), is_fixed: false, fingerprint: String::new() },
    });
    for name in ["os.update_app", "os.skip_update", "os.look_for_updates", "os.limit_app"] {
        let message = Message::new(agent(), "desktop", name, payload.clone());
        assert!(matches!(desk.os.dispatch(message), Err(OsError::Denied(_))), "{name}");
    }
    let elsewhere = PackageSource::Repo {
        repo: "eve/water".into(),
        commit: "02".into(),
        is_fixed: false,
        fingerprint: String::new(),
    };
    payload["source"] = json!(elsewhere);
    let message = Message::new(Actor::Human, "desktop", "os.update_app", payload);
    let error = desk.os.dispatch(message).unwrap_err();
    assert!(error.to_string().contains("another app"), "{error}");
}

#[test]
fn an_app_for_a_later_salmos_says_so_and_has_no_buttons() {
    let (mut desk, published) = desk_with_water();
    let mut later = water("2.0", &["fs_read", "folder:Water"], "cups");
    later.needs = "99.0".into();
    *published.lock().unwrap() = later;
    let says = "It needs SalmOS 99.0.0 or newer, and this is SalmOS";
    assert_eq!(desk.open_updates(), ["Water, 1.0 → 2.0"]);
    assert!(desk.text("drawer").contains(says), "{}", desk.text("drawer"));
    assert!(desk.window("drawer").find("update").is_none());
    assert!(desk.text("water").contains("1 glasses"), "the old one goes on");

    desk.act("drawer", "find", Interaction::Submit(REPO.into()));
    settle(&mut desk);
    let shown = desk.text("drawer");
    assert!(shown.contains(says) && shown.contains("Water"), "{shown}");
    assert!(!shown.contains("This is no app"), "{shown}");
    for button in ["get", "try"] {
        assert!(desk.window("drawer").find(button).is_none(), "{button}");
    }
}

#[test]
fn salmos_looks_once_a_day() {
    let (mut desk, published) = desk_with_water();
    *published.lock().unwrap() = water("1.1", &["fs_read", "folder:Water"], "cups");
    desk.os.look_for_updates();
    settle(&mut desk);
    let update = |desk: &mut Desk| desk.os.system_info().saved_apps.remove(0).update;
    assert_eq!(update(&mut desk), "1.1");
    *published.lock().unwrap() = water("1.2", &["fs_read", "folder:Water"], "mugs");
    desk.os.look_for_updates_daily();
    settle(&mut desk);
    assert_eq!(update(&mut desk), "1.1", "it is still the same day");
}
