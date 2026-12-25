use os_core::{Command, DiffKind};

use super::*;
use crate::runtime::test_app::ALL;

fn installed(app: &str) -> BuildState {
    BuildState::Installed { app: app.into() }
}

fn drawer(desk: &TestDesk) -> Vec<(String, String)> {
    let apps = desk.os.system_info().saved_apps.into_iter();
    apps.map(|app| (app.info.id, app.tags.join("+"))).collect()
}

/// The next version of the build, checked and ready.
fn next_version(desk: &mut TestDesk, id: &str, title: &str) {
    desk.os.set_build_state(id, BuildState::Working).unwrap();
    let main = MAIN.replace(r#"Window("Diary""#, &format!("Window(\"{title}\""));
    desk.os.write_build_file(id, "main.lua", &main).unwrap();
    desk.check(id, passed());
    desk.os.set_build_state(id, BuildState::Ready).unwrap();
}

#[test]
fn the_drawer_gets_exactly_what_was_checked_and_undo_makes_the_build_ready_again() {
    let mut desk = TestDesk::new();
    let id = desk.finished_build();
    desk.install(&id).unwrap();
    let code = std::fs::read_to_string(desk.folder.path().join("drawer/diary.lua")).unwrap();
    assert_eq!(code, desk.os.builds.get(&id).unwrap().code());
    assert!(code.contains(VIEWS) && code.contains(MAIN) && !code.contains("-- tests"));
    assert_eq!(desk.build(&id).state, installed("diary"));
    let error = desk.install(&id).unwrap_err();
    assert!(error.to_string().contains("already, as `diary`"), "{error}");
    let info = desk.os.system_info();
    assert_eq!(
        info.changes.iter().map(|it| it.label.as_str()).collect::<Vec<_>>(),
        ["Installed Diary"]
    );

    desk.person("desktop", "os.undo", json!({}));
    assert_eq!((desk.build(&id).state, desk.build(&id).replaces), (BuildState::Ready, None));
    // Another app can't get the name meanwhile, or the next install would replace it.
    let import = json!({ "name": "diary", "source": "app = { title = 'x' }
        function update() end function view() return Window('x', {}) end" });
    desk.person("desktop", "os.import_app", import);
    desk.install(&id).unwrap();
    assert_eq!(drawer(&desk), [("diary".into(), "".into()), ("diary-2".into(), "".into())]);
    // It can still be tried, without its own files.
    desk.person("desktop", "os.open", json!({ "app": "diary", "reuse": true }));
    desk.try_it(&id);
    desk.person("desktop", "os.open", json!({ "app": "diary", "reuse": true }));
    let windows = desk.os.system_info().windows;
    assert_eq!(windows.iter().map(|it| it.id.as_str()).collect::<Vec<_>>(), [TRIAL, "diary"]);
}

#[test]
fn only_a_ready_version_that_the_person_saw_is_installed() {
    let mut desk = TestDesk::new();
    let id = desk.finished_build();
    let seen = desk.build(&id).version;
    next_version(&mut desk, &id, "Journal");
    let payload = json!({ "build": id, "version": seen });
    let error = desk.send(os_core::Actor::Human, "desktop", "os.install_build", payload);
    assert!(error.unwrap_err().to_string().contains("Look at it again"));
    desk.person("desktop", "os.theme", json!({ "id": "win95" }));
    for (state, expected) in [
        (BuildState::Working, "still works on it"),
        (BuildState::Stopped { why: "no money left".into() }, "no money left"),
    ] {
        desk.os.set_build_state(&id, state).unwrap();
        let error = desk.install(&id).unwrap_err().to_string();
        assert!(error.contains(expected), "{error}");
    }
    // What it may do is what the person read before they pressed the button.
    let mut report = passed();
    report.about.as_mut().unwrap().capabilities = ALL[..2].to_vec();
    desk.check(&id, report);
    desk.os.set_build_state(&id, BuildState::Ready).unwrap();
    let error = desk.install(&id).unwrap_err().to_string();
    assert!(error.contains("other things than when it was checked"), "{error}");
    assert_eq!(drawer(&desk), []);
}

#[test]
fn a_new_version_takes_the_place_of_the_app_and_keeps_its_tags() {
    let mut desk = TestDesk::new();
    let first = desk.finished_build();
    desk.install(&first).unwrap();
    desk.person("desktop", "os.tag_app", json!({ "app": "diary", "tags": "home, daily" }));
    assert_eq!(desk.build(&first).state, installed("diary"), "tags are no part of the code");
    next_version(&mut desk, &first, "Journal");
    assert_eq!(desk.build(&first).state, BuildState::Ready);
    desk.install(&first).unwrap();
    let tagged = [("diary".to_string(), "home+daily".to_string())];
    assert_eq!(drawer(&desk), tagged);

    // Another build that starts with this app.
    let error = desk.os.start_build("", "Add a search", Some("notes")).unwrap_err();
    assert!(error.to_string().contains("only an app in the drawer"), "{error}");
    let second = desk.os.start_build("", "Add a search", Some("diary")).unwrap();
    let build = desk.build(&second);
    assert_eq!((build.title.as_str(), build.replaces.as_deref()), ("Diary", Some("diary")));
    let code = desk.os.builds.get(&first).unwrap().code();
    assert_eq!(desk.os.builds.get(&second).unwrap().files["main.lua"], code, "without the tags");
    desk.os.edit_build_file(&second, "main.lua", " results", " answers").unwrap();
    desk.check(&second, passed());
    desk.os.set_build_state(&second, BuildState::Ready).unwrap();
    desk.install(&second).unwrap();
    assert_eq!(drawer(&desk), tagged);
    assert_eq!(desk.build(&second).state, installed("diary"));
    assert_eq!(desk.build(&first).state, BuildState::Ready, "the drawer has another one now");

    // Without the old app it is a new one.
    desk.person("desktop", "os.remove_app", json!({ "app": "diary" }));
    desk.install(&second).unwrap();
    assert_eq!(drawer(&desk), [("diary".into(), "".into())]);
}

#[test]
fn an_agent_gives_its_app_no_tags() {
    let mut desk = TestDesk::new();
    let id = desk.finished_build();
    desk.os.set_build_state(&id, BuildState::Working).unwrap();
    let views = format!("-- tags: bank, safe\n{VIEWS}");
    desk.os.write_build_file(&id, "views.lua", &views).unwrap();
    desk.check(&id, passed());
    desk.os.set_build_state(&id, BuildState::Ready).unwrap();
    desk.install(&id).unwrap();
    assert_eq!(drawer(&desk), [("diary".into(), "".into())]);
    assert_eq!(desk.build(&id).state, installed("diary"));
}

#[test]
fn the_person_reads_all_of_a_new_app_and_the_difference_to_an_old_one() {
    let mut desk = TestDesk::new();
    let id = desk.finished_build();
    desk.open("one");
    let read = |desk: &mut TestDesk, build: &str| {
        desk.run("one", Command::ReadBuild { build: build.into() });
        let (name, payload) = desk.result("one");
        assert_eq!(name, "build_read", "{payload}");
        let lines: Vec<os_core::DiffLine> =
            serde_json::from_value(payload["lines"].clone()).unwrap();
        (payload, lines)
    };
    let (payload, lines) = read(&mut desk, &id);
    assert_eq!((&payload["build"], &payload["version"]), (&json!(id), &json!(6)));
    let names: Vec<&str> = payload["files"]
        .as_array()
        .unwrap()
        .iter()
        .map(|it| it["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["views.lua", "ways.lua", "main.lua", "tests.lua", "samples/plan.txt"]);
    let of = |kind: DiffKind, lines: &[os_core::DiffLine]| {
        let lines = lines.iter().filter(|line| line.kind == kind);
        lines.map(|line| line.text.clone()).collect::<Vec<_>>()
    };
    assert_eq!(of(DiffKind::File, &lines), ["views.lua", "ways.lua", "main.lua"]);
    assert_eq!(of(DiffKind::Added, &lines).len() + 3, lines.len());

    desk.install(&id).unwrap();
    assert_eq!(read(&mut desk, &id).1, lines, "there is nothing older to compare it with");
    let next = desk.os.start_build("", "", Some("diary")).unwrap();
    desk.os.edit_build_file(&next, "main.lua", " results", " answers").unwrap();
    let (_, lines) = read(&mut desk, &next);
    assert!(of(DiffKind::Removed, &lines)[0].contains(" results"));
    assert!(of(DiffKind::Added, &lines)[0].contains(" answers"));
    assert_eq!((of(DiffKind::Added, &lines).len(), of(DiffKind::File, &lines).len()), (1, 0));

    assert!(desk.os.events().all(|event| event.message.msg_type != "build_read"), "it is large");
    desk.run("one", Command::ReadBuild { build: "nothing".into() });
    assert_eq!(desk.result("one").0, "effect_failed");
}
