//! Apps that come as packages, with a version and sometimes with data.

use os_core::{Package, PackageSource};

use super::memory::TRIPS;
use super::*;

fn trips() -> Package {
    let text = json!({
        "id": "city-trips", "name": "Trips", "version": "1.2", "about": "Plans a trip",
        "may": ["fs_read"], "tags": ["travel"], "data": { "trips": ["Rome"], "other": 1 },
        "files": { "app.lua": TRIPS.replace("title =", "capabilities = { 'fs_read', 'shell' }, title =") },
    });
    Package::read(&text.to_string()).unwrap()
}

fn repo() -> PackageSource {
    PackageSource::Repo { repo: "ana/trips".into(), commit: "0123".into() }
}

fn install(desk: &mut TestDesk, package: &Package) {
    let payload = json!({ "package": package, "source": repo() });
    desk.person("desktop", "os.import_app", payload);
}

#[test]
fn a_package_brings_its_name_its_limit_and_its_data() {
    let mut desk = TestDesk::new();
    install(&mut desk, &trips());
    assert_eq!(desk.saved(), saved(&[("city-trips", "travel")]));
    let app = desk.info().saved_apps.remove(0);
    assert_eq!(app.may.words(), ["fs_read"], "the package doesn't allow more");
    assert_eq!(app.foreign[0].to_string(), "github.com/ana/trips");
    let installed = app.installed.unwrap();
    assert_eq!((&installed.version[..], &installed.source), ("1.2", &repo()));
    assert!(!installed.is_changed);
    desk.open("city-trips");
    assert_eq!(desk.model("city-trips")["trips"], json!(["Rome"]));
}

#[test]
fn a_changed_app_still_knows_its_package() {
    let mut desk = TestDesk::new();
    install(&mut desk, &trips());
    desk.person("desktop", "os.tag_app", json!({ "app": "city-trips", "tags": "home" }));
    desk.open("city-trips");
    desk.person("city-trips", "os.save_app", json!({}));
    let installed = |desk: &mut TestDesk| desk.info().saved_apps.remove(0).installed.unwrap();
    assert!(!installed(&mut desk).is_changed);
    desk.os.patch_app(agent(), "city-trips", PATCH).unwrap();
    desk.person("city-trips", "os.save_app", json!({}));
    assert!(installed(&mut desk).is_changed);
    assert_eq!(desk.saved(), saved(&[("city-trips", "home")]));
    desk.person("desktop", "os.undo", json!({}));
    assert!(!installed(&mut desk).is_changed);
}

#[test]
fn data_leave_only_when_the_person_wants_it() {
    let mut desk = TestDesk::with_trips(&["Rome", "Oslo"]);
    let export = |desk: &mut TestDesk, with_data: bool| {
        let payload = json!({ "app": "trips", "with_data": with_data });
        desk.person("trips", "os.export_app", payload);
        Package::read(&desk.read("apps/trips.salmos").unwrap()).unwrap()
    };
    assert_eq!(export(&mut desk, false).data, None);
    let package = export(&mut desk, true);
    assert_eq!(package.data, Some(json!({ "trips": ["Rome", "Oslo"] })));

    let mut other = TestDesk::new();
    install(&mut other, &package);
    other.open("trips");
    assert_eq!(other.model("trips")["trips"], json!(["Rome", "Oslo"]));
}

#[test]
fn only_an_app_gets_into_the_drawer() {
    let mut desk = TestDesk::new();
    let mut theme = trips();
    theme.kind = os_core::PackageKind::Theme;
    for package in [theme, Package { entry: "x.lua".into(), ..trips() }] {
        let payload = json!({ "package": package, "source": repo() });
        let error = desk.refuses(Actor::Human, "os.import_app", payload);
        assert!(error.to_string().contains("no app in it"), "{error}");
    }
}

#[test]
fn an_app_from_a_friend_gets_its_updates_after_getting_it_from_its_repository() {
    let mut desk = TestDesk::new();
    let get = |source: &PackageSource| json!({ "package": trips(), "source": source });
    let friend = PackageSource::Person { handle: "ana".into() };
    desk.person("desktop", "os.import_app", get(&friend));
    desk.person("desktop", "os.tag_app", json!({ "app": "city-trips", "tags": "home" }));
    desk.person("desktop", "os.import_app", get(&repo()));
    assert_eq!(desk.saved(), saved(&[("city-trips", "home")]), "it is still the same app");
    let source = |desk: &mut TestDesk| desk.info().saved_apps.remove(0).installed.unwrap().source;
    assert_eq!(source(&mut desk), repo());
    // Neither another place nor the same one a second time.
    let other = PackageSource::Repo { repo: "eve/trips".into(), commit: "0123".into() };
    for again in [friend, other, repo()] {
        desk.refuses(Actor::Human, "os.import_app", get(&again));
    }
    assert_eq!(source(&mut desk), repo());
}
