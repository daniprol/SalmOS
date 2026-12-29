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
    PackageSource::Repo {
        repo: "ana/trips".into(),
        commit: "0123".into(),
        is_fixed: false,
        fingerprint: String::new(),
    }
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
fn a_package_for_a_later_salmos_stays_out() {
    let mut desk = TestDesk::new();
    let later = Package { needs: "99.0".into(), ..trips() };
    for name in ["os.import_app", "os.try_app"] {
        let payload = json!({ "package": later, "source": repo() });
        let error = desk.refuses(Actor::Human, name, payload).to_string();
        assert!(error.contains("needs SalmOS 99.0.0 or newer"), "{error}");
    }
    assert!(desk.saved().is_empty());
}

#[test]
fn a_package_says_which_salmos_it_needs() {
    let mut desk = TestDesk::new();
    let needs = |desk: &mut TestDesk| {
        desk.person("desktop", "os.export_app", json!({ "app": "city-trips" }));
        Package::read(&desk.read("apps/city-trips.salmos").unwrap()).unwrap().needs
    };
    install(&mut desk, &Package { needs: "0.5".into(), ..trips() });
    assert_eq!(needs(&mut desk), "0.5", "the words of its author");
    // Nobody knows what the change needs.
    desk.open("city-trips");
    desk.os.patch_app(agent(), "city-trips", PATCH).unwrap();
    desk.person("city-trips", "os.save_app", json!({}));
    assert_eq!(needs(&mut desk), os_core::Version::own().to_string());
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
    let other = PackageSource::Repo {
        repo: "eve/trips".into(),
        commit: "0123".into(),
        is_fixed: false,
        fingerprint: String::new(),
    };
    for again in [friend, other, repo()] {
        desk.refuses(Actor::Human, "os.import_app", get(&again));
    }
    assert_eq!(source(&mut desk), repo());
}

/// The package with this name and version, and with code of its own.
fn package(name: &str, version: &str) -> Package {
    let code = TRIPS.replace("title =", &format!("about = '{name} {version}', title ="));
    let text =
        json!({ "id": "app", "name": name, "version": version, "files": { "app.lua": code } });
    Package::read(&text.to_string()).unwrap()
}

fn at(repo: &str, commit: &str, is_fixed: bool) -> PackageSource {
    PackageSource::Repo {
        repo: repo.into(),
        commit: commit.into(),
        is_fixed,
        fingerprint: String::new(),
    }
}

fn get(desk: &mut TestDesk, package: &Package, source: &PackageSource) {
    let payload = json!({ "package": package, "source": source });
    desk.person("desktop", "os.import_app", payload);
}

/// Of each app its id, its version and where it is from.
fn installed(desk: &mut TestDesk) -> Vec<(String, String, String)> {
    let apps = desk.info().saved_apps.into_iter();
    let line = |app: os_core::SavedApp| {
        let installed = app.installed.unwrap();
        (app.info.id, installed.version, installed.source.to_string())
    };
    apps.map(line).collect()
}

fn line(id: &str, version: &str, source: &str) -> (String, String, String) {
    (id.into(), version.into(), source.into())
}

#[test]
fn two_folders_of_a_repository_are_two_apps() {
    let mut desk = TestDesk::new();
    get(&mut desk, &package("Trips", "1"), &at("ana/apps/trips", "01", false));
    get(&mut desk, &package("Water", "1"), &at("ana/apps/water", "01", false));
    let (trips, water) = ("github.com/ana/apps/trips", "github.com/ana/apps/water");
    assert_eq!(installed(&mut desk), [line("app", "1", trips), line("app-2", "1", water)]);

    let newer = package("Water", "2");
    let update = |app: &str, source: PackageSource| json!({ "app": app, "package": newer, "source": source });
    let wrong = update("app", at("ana/apps/water", "02", false));
    let error = desk.refuses(Actor::Human, "os.update_app", wrong);
    assert!(error.to_string().contains("another app"), "{error}");
    let right = update("app-2", at("ana/apps/water", "02", false));
    desk.person("desktop", "os.update_app", right);
    assert_eq!(installed(&mut desk), [line("app", "1", trips), line("app-2", "2", water)]);
}

#[test]
fn another_version_takes_the_place_of_the_one_that_is_there() {
    let mut desk = TestDesk::new();
    get(&mut desk, &package("Trips", "1"), &at("ana/apps/trips@v1", "01", true));
    desk.person("desktop", "os.tag_app", json!({ "app": "app", "tags": "home" }));
    let update = json!({
        "app": "app", "package": package("Trips", "2"), "source": at("ana/apps/trips", "02", false),
    });
    desk.refuses(Actor::Human, "os.update_app", update);
    // The person asks for another address of the same app.
    get(&mut desk, &package("Trips", "2"), &at("Ana/apps/trips@beta", "02", false));
    assert_eq!(installed(&mut desk), [line("app", "2", "github.com/Ana/apps/trips@beta")]);
    // Also when the code is the same there.
    get(&mut desk, &package("Trips", "2"), &at("ana/apps/trips", "03", false));
    assert_eq!(installed(&mut desk), [line("app", "2", "github.com/ana/apps/trips")]);
    assert_eq!(desk.saved(), saved(&[("app", "home")]));
    desk.person("desktop", "os.undo", json!({}));
    assert_eq!(installed(&mut desk), [line("app", "2", "github.com/Ana/apps/trips@beta")]);
}

#[test]
fn an_app_that_somebody_changed_stays_beside_another_version() {
    let mut desk = TestDesk::new();
    get(&mut desk, &package("Trips", "1"), &at("ana/trips", "01", false));
    desk.open("app");
    desk.os.patch_app(agent(), "app", PATCH).unwrap();
    desk.person("app", "os.save_app", json!({}));
    get(&mut desk, &package("Trips", "2"), &at("ana/trips", "02", false));
    let versions: Vec<String> = installed(&mut desk).into_iter().map(|it| it.1).collect();
    assert_eq!(versions, ["1", "2"]);
}
