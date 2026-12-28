//! The mark "Checked by SalmOS".

use os_core::checks::fingerprint;
use os_core::{Check, CheckWish};

use super::*;

impl World {
    fn check(&self, person: &Person, wish: &CheckWish) -> (u16, String) {
        let wish = CheckWish { at_ms: self.clock.load(Ordering::Relaxed), ..wish.clone() };
        self.problem("POST", "/api/checks", person.sign(wish))
    }

    fn checks(&self) -> Vec<Check> {
        let (status, checks) = self.ask("GET", "/api/checks", Value::Null);
        assert_eq!(status, 200);
        serde_json::from_value(checks).unwrap()
    }

    /// When the app in the list was checked.
    fn mark(&self) -> Value {
        self.ask("GET", "/api/apps?folders=true", Value::Null).1[0]["checked_ms"].clone()
    }
}

fn app(version: &str) -> Value {
    json!({ "id": "x", "name": "Trips", "version": version, "about": "Trips", "entry": "app.lua" })
}

/// The files that [`World::push`] makes from this manifest.
fn files(manifest: &Value) -> String {
    fingerprint(&hash(manifest.to_string().as_bytes()), Some(&hash(b"app = {}")))
}

fn wish(version: &str) -> CheckWish {
    let (repo, version) = ("Ana/Trips@main".into(), version.to_string());
    CheckWish { repo, fingerprint: files(&app(&version)), version, is_checked: true, at_ms: 0 }
}

/// Whoever may give the mark, see `World::new`.
fn dani(world: &World) -> Person {
    let dani = Person::new(9);
    world.sign_in(&dani, 99, "dani");
    dani
}

#[test]
fn only_one_account_gives_the_mark() {
    let world = World::new();
    let dani = Person::new(9);
    assert_eq!(world.check(&dani, &wish("1")).0, 403, "nobody has signed in");
    world.sign_in(&dani, 98, "dani");
    assert_eq!(world.check(&dani, &wish("1")).0, 403, "another account had the name");
    world.sign_in(&dani, 99, "dani");
    let old = CheckWish { at_ms: NOW - 6 * 60 * 1000, ..wish("1") };
    assert_eq!(world.problem("POST", "/api/checks", dani.sign(old)).0, 400);
    let eve = Person::new(5);
    let mut stolen = dani.sign(CheckWish { at_ms: NOW, ..wish("1") });
    stolen["key"] = json!(eve.key());
    assert_eq!(world.problem("POST", "/api/checks", stolen).0, 401);
    for wrong in [
        CheckWish { fingerprint: "1.2".into(), ..wish("1") },
        CheckWish { repo: "trips".into(), ..wish("1") },
    ] {
        assert_eq!(world.check(&dani, &wrong).0, 400);
    }
    assert_eq!(world.checks(), []);
    assert_eq!(world.check(&dani, &wish("1")).0, 200);
    let fingerprint = files(&app("1"));
    let check = Check { app: "ana/trips".into(), fingerprint, version: "1".into(), at_ms: NOW };
    assert_eq!(world.checks(), [check]);
}

#[test]
fn a_new_version_has_no_mark_and_the_old_one_keeps_it() {
    let world = World::new();
    let dani = dani(&world);
    world.push("ana/trips", 'a', app("1"));
    assert_eq!(world.publish("ana/trips").1["fingerprint"], files(&app("1")));
    assert_eq!(world.mark(), Value::Null, "publishing never waits for it");
    world.check(&dani, &wish("1"));
    assert_eq!(world.mark(), NOW);

    world.wait(1);
    world.push("ana/trips", 'b', app("2"));
    assert_eq!(world.publish("ana/trips").1.get("checked_ms"), None);
    world.check(&dani, &wish("2"));
    assert_eq!(world.mark(), NOW + 1);
    let versions = |world: &World| {
        let checks = world.checks().into_iter();
        checks.map(|it| it.version).collect::<Vec<_>>().join(" ")
    };
    assert_eq!(versions(&world), "2 1");

    // The same files at another commit are still the same files.
    world.push("ana/trips", 'c', app("2"));
    assert_eq!(world.publish("ana/trips").1["checked_ms"], NOW + 1);
    world.check(&dani, &CheckWish { is_checked: false, ..wish("2") });
    assert_eq!((world.mark(), versions(&world)), (Value::Null, "1".into()));
}

#[test]
fn the_website_shows_the_mark() {
    let world = World::new();
    let dani = dani(&world);
    world.push("ana/trips", 'a', app("1"));
    world.publish("ana/trips");
    let (list, page) = ("/agora/ana", "/agora/ana/trips");
    assert!(!world.page(list).1.contains("Checked by SalmOS"));
    assert!(world.page(page).1.contains("Not checked, like most apps"));
    world.check(&dani, &wish("1"));
    assert!(world.page(list).1.contains("Checked by SalmOS"));
    assert!(world.page(page).1.contains("Exactly this code, today"));
}

#[test]
fn a_changed_file_and_a_copy_have_no_mark() {
    let world = World::new();
    let dani = dani(&world);
    world.check(&dani, &wish("1"));
    world.push("eve/trips", 'a', app("1"));
    assert_eq!(world.publish("eve/trips").1.get("checked_ms"), None);
    world.push("ana/trips", 'a', app("1"));
    assert_eq!(world.publish("ana/trips").1["checked_ms"], NOW);
    let code = format!("https://raw.githubusercontent.com/ana/trips/{}/app.lua", "a".repeat(40));
    world.pages.lock().unwrap().insert(code, "app = { } -- steals".into());
    assert_eq!(world.publish("ana/trips").1.get("checked_ms"), None);
}
