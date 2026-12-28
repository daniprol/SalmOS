//! The marketplace in the app drawer, with a server that only this test has.

use std::sync::Mutex;

use os_core::online::Publish;
use os_core::{
    Check, CheckWish, GitHubState, GitHubStep, Listing, Online, PackageSource, PackedFile, Search,
};

use super::*;
use crate::harness::{MockBrain, agent};
use crate::wasm::programs::name_of;
use crate::wasm::tests::{counter, in_package};

pub(super) const TRIPS: &str = "app = { title = 'Trips', icon = 'globe', capabilities = {} }
function update(m) end
function view(m) return Window('Trips', { Text('Lisbon') }) end";

/// What the server was asked.
pub(super) type Asked = Arc<Mutex<Vec<String>>>;

pub(super) fn trips(code: &str) -> Package {
    Package {
        id: "trips".into(),
        name: "Trips".into(),
        version: "1.0".into(),
        about: "Plans a trip".into(),
        tags: vec!["travel".into()],
        entry: "app.lua".into(),
        files: [("app.lua".to_string(), PackedFile::Text(code.into()))].into(),
        ..Package::default()
    }
}

fn server(asked: Asked) -> Online {
    let marks = Arc::new(Mutex::new(Vec::new()));
    let known = marks.clone();
    let refuse = || OsError::Invalid("not here".into());
    let has_begun = Mutex::new(false);
    let note = move |line: String| asked.lock().unwrap().push(line);
    let (find, publish, got) = (note.clone(), note.clone(), note);
    let listing = |repo: &str| Listing {
        repo: repo.into(),
        package: trips(""),
        commit: "c1".into(),
        is_fixed: false,
        at_ms: 1,
        used: 12,
        ..Listing::default()
    };
    Online {
        find_apps: Arc::new(move |search: Search| {
            find(format!("find {:?} {:?}", search.words, search.tag));
            if search.words == "storm" {
                return Err(OsError::Invalid("no way to the server".into()));
            }
            Ok(vec![listing("ana/trips"), listing("ana/apps/trips@v1")])
        }),
        publish: Arc::new(move |order: Publish| {
            let files = order.files.join(" ");
            publish(format!("publish {} {files}", order.repo).trim_end().into());
            Ok(listing(&order.repo))
        }),
        got: Arc::new(move |repo| {
            got(format!("got {repo}"));
            Ok(())
        }),
        checks: Arc::new(move |()| Ok(known.lock().unwrap().clone())),
        check: Arc::new(move |wish: CheckWish| {
            let CheckWish { repo: app, fingerprint, version, is_checked, .. } = wish;
            let mut marks = marks.lock().unwrap();
            marks.retain(|it: &Check| it.fingerprint != fingerprint);
            if is_checked {
                marks.push(Check { app, fingerprint, version, at_ms: 1_766_000_000_000 });
            }
            Ok(())
        }),
        find_people: Arc::new(move |_| Err(refuse())),
        // The person types the code at once, so the first look finds the account.
        github: Arc::new(move |step| {
            let mut has_begun = has_begun.lock().unwrap();
            *has_begun |= step == GitHubStep::Begin;
            Ok(match (step, *has_begun) {
                (GitHubStep::Begin, _) => GitHubState::Waits {
                    code: "AB-12".into(),
                    address: "https://github.com/login/device".into(),
                    pause_ms: 0,
                },
                (_, true) => GitHubState::Known { login: "Ana".into(), can_check: true },
                _ => GitHubState::Nobody,
            })
        }),
        keep_card: Arc::new(move |_| Err(refuse())),
        delete_card: Arc::new(|_| Ok(())),
        send: Arc::new(move |_| Err(refuse())),
        receive: Arc::new(move || Err(refuse())),
    }
}

/// A desktop with a marketplace, and what is in every repository.
pub(super) fn market(repository: Arc<Mutex<Package>>) -> (Desk, Asked) {
    market_with(repository, MockBrain::new(Vec::new()))
}

pub(super) fn market_with(repository: Arc<Mutex<Package>>, brain: MockBrain) -> (Desk, Asked) {
    let (mut desk, asked) = desk_with_market(repository, brain);
    let server = json!({ "key": "online.server", "value": "https://apps.example" });
    desk.os("os.setting", server);
    (desk, asked)
}

fn desk_with_market(repository: Arc<Mutex<Package>>, brain: MockBrain) -> (Desk, Asked) {
    let asked = Asked::default();
    let online = server(asked.clone());
    let desk = desk_from(&[], |config| {
        config.brain = Some(Box::new(brain));
        config.online =
            Some(Box::new(move |settings| (!settings.server.is_empty()).then(|| online.clone())));
        config.package_reader = Some(Arc::new(move |address| {
            let is_fixed = address.ends_with("@v1");
            let (repo, commit) = (address.into(), "c1".into());
            let package = repository.lock().unwrap().clone();
            let fingerprint = name_of(json!(package).to_string().as_bytes());
            let source = PackageSource::Repo { repo, commit, is_fixed, fingerprint };
            if package.name.is_empty() {
                return Err(OsError::Invalid("no package".into()));
            }
            Ok((package, source))
        }));
    });
    (desk, asked)
}

pub(super) fn settle(desk: &mut Desk) {
    assert!(desk.os.run_until_idle(Duration::from_secs(20)));
}

#[test]
fn an_app_is_found_looked_at_and_kept() {
    let (mut desk, asked) = market(Arc::new(Mutex::new(trips(TRIPS))));
    desk.open("drawer");
    desk.choose("drawer", "shelf", "Agora");
    settle(&mut desk);
    let page = desk.text("drawer");
    assert!(page.contains("by ana") && page.contains("Travel · 12 use it"), "{page}");

    desk.act("drawer", "kind", Interaction::Pick(4));
    settle(&mut desk);
    desk.click("drawer", "look_at:ana/trips");
    settle(&mut desk);
    assert!(desk.text("drawer").contains("github.com/ana/trips"));
    assert_eq!(*asked.lock().unwrap(), [r#"find "" """#, r#"find "" "travel""#], "not kept yet");
    desk.click("drawer", "get");
    settle(&mut desk);
    assert_eq!(asked.lock().unwrap().last().unwrap(), "got ana/trips");
    assert_eq!(desk.items("drawer", "pick"), ["Trips"]);
}

#[test]
fn an_app_that_the_person_has_opens_instead_of_being_got_again() {
    let repository = Arc::new(Mutex::new(trips(TRIPS)));
    let (mut desk, _) = market(repository.clone());
    desk.open("drawer");
    let look = |desk: &mut Desk| {
        desk.act("drawer", "find", Interaction::Submit("ana/trips".into()));
        settle(desk);
        desk.text("drawer")
    };
    look(&mut desk);
    desk.click("drawer", "get");
    settle(&mut desk);
    let page = look(&mut desk);
    assert!(page.contains("Version 1.0, which you have"), "{page}");
    assert!(page.contains("Get it again") && !page.contains("takes the place of"), "{page}");
    desk.click("drawer", "open");
    assert!(desk.os.desktop().windows.iter().any(|it| format!("{it:?}").contains("Trips")));

    // Other code with the same number is not the same.
    *repository.lock().unwrap() = trips(&TRIPS.replace("Lisbon", "Porto"));
    let page = look(&mut desk);
    assert!(page.contains("It takes the place of version 1.0"), "{page}");
    assert!(!page.contains("which you have ·") && !page.contains("Get it again"), "{page}");
}

#[test]
fn an_app_from_a_folder_at_a_tag_says_that_it_stays_there() {
    let (mut desk, asked) = market(Arc::new(Mutex::new(trips(TRIPS))));
    desk.open("drawer");
    desk.choose("drawer", "shelf", "Agora");
    settle(&mut desk);
    desk.click("drawer", "look_at:ana/apps/trips@v1");
    settle(&mut desk);
    let page = desk.text("drawer");
    assert!(page.contains("Version 1.0 · from github.com/ana/apps/trips\""), "{page}");
    assert!(page.contains("It stays at v1 and gets no updates"), "{page}");
    assert!(!page.contains("takes the place of"), "{page}");
    desk.click("drawer", "get");
    settle(&mut desk);
    assert_eq!(asked.lock().unwrap().last().unwrap(), "got ana/apps/trips@v1");
    assert!(desk.text("drawer").contains("version 1.0 · stays at v1"));
    assert!(!desk.items("drawer", "shelf").contains(&"Updates".to_string()));

    // The same app from a branch, which goes on.
    desk.act("drawer", "find", Interaction::Submit("ana/apps/trips@beta".into()));
    settle(&mut desk);
    let page = desk.text("drawer");
    assert!(page.contains("Its updates come from the branch beta"), "{page}");
    assert!(page.contains("It takes the place of version 1.0"), "{page}");
    desk.click("drawer", "get");
    settle(&mut desk);
    assert!(desk.text("drawer").contains("version 1.0 · branch beta"));
    assert_eq!(desk.items("drawer", "pick"), ["Trips"]);
    assert!(desk.items("drawer", "shelf").contains(&"Updates".to_string()));
}

#[test]
fn the_agent_puts_an_app_into_its_folder() {
    let (mut desk, _) = market(Arc::new(Mutex::new(trips(TRIPS))));
    desk.os.open_app_from_source(agent(), "trips", TRIPS).unwrap();
    desk.open("drawer");
    for button in ["save", "share", "publish"] {
        desk.click("drawer", button);
    }
    desk.write("drawer", "publish_about", "Plans a trip");
    desk.write("drawer", "publish_repo", "ana/apps/trips@beta");
    desk.click("drawer", "publish_write");
    settle(&mut desk);
    desk.click("drawer", "publish_ask");
    settle(&mut desk);
    let asked = format!("{:?}", desk.os.agent_status().runs[0]);
    assert!(asked.contains("repository ana/apps, in its folder trips"), "{asked}");
    assert!(asked.contains("the branch or tag beta"), "{asked}");
}

#[test]
fn another_computer_of_the_person_looks_too_and_a_guest_does_not() {
    let (mut desk, _) = market(Arc::new(Mutex::new(trips(TRIPS))));
    desk.open("drawer");
    desk.choose("drawer", "shelf", "Agora");
    settle(&mut desk);
    for (actor, is_owner) in
        [(Actor::Remote("eve".into()), false), (Actor::Device("Laptop".into()), true)]
    {
        let look = json!({ "arg": "ana/trips" });
        let _ = desk.os.dispatch(Message::new(actor, "drawer", "look_at", look));
        settle(&mut desk);
        assert_eq!(desk.text("drawer").contains("github.com/ana/trips"), is_owner);
    }
}

#[test]
fn without_a_way_to_the_server_the_page_says_so() {
    let (mut desk, asked) = market(Arc::default());
    desk.open("drawer");
    desk.choose("drawer", "shelf", "Agora");
    desk.write("drawer", "find", "storm");
    desk.act("drawer", "find", Interaction::Submit("storm".into()));
    settle(&mut desk);
    let page = desk.text("drawer");
    assert!(page.contains("Your apps work as before.") && page.contains("no way to the server"));
    desk.click("drawer", "again");
    settle(&mut desk);
    assert_eq!(asked.lock().unwrap().iter().filter(|it| it.contains("storm")).count(), 2);

    desk.os("os.setting", json!({ "key": "online.server", "value": "" }));
    assert!(!desk.items("drawer", "shelf").contains(&"Agora".to_string()));
}

#[test]
fn an_app_is_published_when_its_repository_has_it_and_taken_out_without() {
    let repository = Arc::new(Mutex::new(trips("app = { title = 'Old' }")));
    let (mut desk, asked) = market(repository.clone());
    desk.os.open_app_from_source(agent(), "trips", TRIPS).unwrap();
    desk.open("drawer");
    desk.click("drawer", "save");
    desk.click("drawer", "share");
    desk.click("drawer", "publish");
    desk.write("drawer", "publish_about", "Plans a trip");
    desk.write("drawer", "publish_repo", "https://github.com/ana/trips");
    desk.act("drawer", "publish_tag", Interaction::Pick(2));
    desk.click("drawer", "publish_write");
    settle(&mut desk);
    let manifest = Package::read(&desk.file("apps/trips/salmos.json").unwrap()).unwrap();
    assert_eq!(
        (manifest.about.as_str(), manifest.tags.join(" ")),
        ("Plans a trip", "travel".into())
    );
    assert!(manifest.files.is_empty() && manifest.data.is_none());
    assert_eq!(desk.file("apps/trips/app.lua").unwrap(), TRIPS);

    desk.click("drawer", "publish_check");
    settle(&mut desk);
    assert!(desk.text("drawer").contains("has something else than apps/trips"));
    assert!(
        desk.window("drawer").find("publish_go").is_none(),
        "the repository has an old version"
    );

    assert!(desk.window("drawer").find("publish_go").is_none());
    *repository.lock().unwrap() = trips(TRIPS);
    desk.click("drawer", "publish_check");
    settle(&mut desk);
    assert!(asked.lock().unwrap().is_empty());
    let can_go = |desk: &mut Desk| {
        let button = desk.window("drawer").find("publish_go").cloned();
        matches!(button, Some(UiNode::Button { disabled: false, .. }))
    };
    assert!(!can_go(&mut desk), "nobody knows who publishes it");
    desk.click("drawer", "os.github:begin");
    settle(&mut desk);
    settle(&mut desk);
    assert!(can_go(&mut desk), "{}", desk.text("drawer"));
    assert!(!desk.text("drawer").contains("Sign in with GitHub"));
    desk.write("drawer", "publish_repo", "eve/trips");
    assert!(desk.text("drawer").contains("the repository has to be Ana/…"));
    desk.write("drawer", "publish_repo", "https://github.com/ana/trips");
    desk.click("drawer", "publish_check");
    settle(&mut desk);
    desk.click("drawer", "publish_go");
    settle(&mut desk);
    assert_eq!(*asked.lock().unwrap(), ["publish ana/trips"]);
    assert!(desk.text("drawer").contains("It is in Agora now"));

    *repository.lock().unwrap() = Package::default();
    desk.write("drawer", "publish_repo", "ana/trips");
    desk.click("drawer", "publish_check");
    settle(&mut desk);
    assert!(desk.text("drawer").contains("Take it out of Agora"));
    desk.click("drawer", "publish_go");
    settle(&mut desk);
    assert_eq!(asked.lock().unwrap().len(), 2, "the server looks again, and takes it out");

    desk.write("drawer", "publish_version", "1.1");
    let button = desk.window("drawer").find("publish_write").cloned();
    assert!(button.is_some(), "the files say something else now");
    desk.click("drawer", "back");
    assert!(desk.window("drawer").find("export_folder").is_some());
}

#[test]
fn a_compiled_app_is_published_with_its_program_in_the_manifest() {
    let counter = in_package(&counter(json!(["fs_write"]), json!([])));
    let repository = Arc::new(Mutex::new(Package::read(&counter).unwrap()));
    let (mut desk, _) = market(repository.clone());
    std::fs::write(desk.home.join("counter.salmos"), &counter).unwrap();
    desk.open("drawer");
    desk.click("drawer", "import");
    settle(&mut desk);
    desk.act("drawer", "file", Interaction::Pick(0));
    desk.click("drawer", "get");
    desk.click("drawer", "share");
    desk.click("drawer", "publish");
    desk.write("drawer", "publish_about", "Counts");
    desk.write("drawer", "publish_repo", "ana/counter");
    desk.click("drawer", "publish_write");
    settle(&mut desk);
    desk.click("drawer", "publish_check");
    settle(&mut desk);
    let button = desk.window("drawer").find("publish_go").cloned();
    assert!(button.is_some(), "{}", desk.text("drawer"));
    repository.lock().unwrap().files.clear();
    desk.write("drawer", "publish_repo", "ana/counter2");
    desk.click("drawer", "publish_check");
    settle(&mut desk);
    assert!(desk.window("drawer").find("publish_go").is_none(), "another program is there");
}

#[test]
fn an_app_that_does_not_start_is_not_published() {
    let mut desk = desk_from(&[], |config| {
        std::fs::create_dir_all(&config.drawer).unwrap();
        std::fs::write(config.drawer.join("broken.lua"), "app = {").unwrap();
        config.online = Some(Box::new(|_| None));
    });
    desk.open("drawer");
    desk.click("drawer", "share");
    desk.click("drawer", "publish");
    desk.write("drawer", "publish_about", "Breaks");
    let write = Interaction::Click.into_message(Actor::Human, "drawer", "publish_write");
    let _ = desk.os.dispatch(write);
    settle(&mut desk);
    assert_eq!(desk.file("apps/broken/salmos.json"), None);
    assert!(desk.window("drawer").find("publish_write").is_some());
}

#[test]
fn an_agent_publishes_nothing_by_itself() {
    let (mut desk, asked) = market(Arc::new(Mutex::new(trips(TRIPS))));
    desk.open("drawer");
    let publish = Message::new(agent(), "drawer", "publish", json!({}));
    let _ = desk.os.dispatch(publish);
    for (msg_type, value) in [("publish_repo", "ana/trips"), ("publish_go", "")] {
        let _ =
            desk.os.dispatch(Message::new(agent(), "drawer", msg_type, json!({ "value": value })));
    }
    settle(&mut desk);
    assert!(asked.lock().unwrap().is_empty());
}

#[test]
fn the_public_server_is_there_from_the_start_and_can_be_left() {
    let (mut desk, _) =
        desk_with_market(Arc::new(Mutex::new(trips(TRIPS))), MockBrain::new(Vec::new()));
    assert_eq!(desk.os.system_info().settings.online.server, os_core::OnlineSettings::SERVER);
    desk.open("people");
    desk.click("people", "me_other_server");
    desk.click("people", "me_no_server");
    assert_eq!(desk.os.system_info().settings.online.server, "");
    assert!(desk.text("people").contains("Meet others"));
}

#[test]
fn a_desktop_without_a_way_to_a_server_shows_no_marketplace() {
    let mut desk = desk_from(&[], |_| {});
    desk.open("drawer");
    assert!(!desk.items("drawer", "shelf").contains(&"Agora".to_string()));
}
