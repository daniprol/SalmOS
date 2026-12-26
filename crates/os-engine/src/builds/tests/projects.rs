use std::fs;

use super::*;
use crate::builds::Projects;
use crate::effects::links::{link_file, link_folder};

fn parts(build: &Build) -> Vec<(&str, usize)> {
    build.parts.iter().map(|part| (part.name.as_str(), part.lines)).collect()
}

#[test]
fn a_change_of_the_code_is_a_new_version_that_nobody_checked() {
    let mut desk = TestDesk::new();
    let id = desk.finished_build();
    let before = desk.build(&id);
    assert_eq!(parts(&before), [("views.lua", 2), ("ways.lua", 21), ("main.lua", 18)]);
    assert_eq!(before.checks.as_ref().unwrap().passed, 2);
    let redraw = desk.os.version();
    desk.now.set(desk.now.get() + 5);

    desk.change_main(&id, "Diary\", icon", "Journal\", icon");
    let after = desk.build(&id);
    assert_eq!((after.version, after.checks.as_ref()), (before.version + 1, None));
    assert_eq!((after.at_ms, after.state), (before.at_ms + 5, BuildState::Working));
    assert!(desk.os.version() > redraw);
    let error = desk.os.set_build_state(&id, BuildState::Ready).unwrap_err();
    assert!(error.to_string().contains("was not checked yet"), "{error}");

    // The same text again is no change.
    desk.os.write_build_file(&id, "views.lua", VIEWS).unwrap();
    assert_eq!(desk.build(&id).version, after.version);
    desk.os.delete_build_file(&id, "views.lua").unwrap();
    assert_eq!(parts(&desk.build(&id)), [("ways.lua", 21), ("main.lua", 18)]);
    let error = desk.os.delete_build_file(&id, "views.lua").unwrap_err();
    assert!(error.to_string().contains("only main.lua, samples/plan.txt"), "{error}");
}

#[test]
fn only_a_build_that_passed_its_checks_is_ready() {
    let mut desk = TestDesk::new();
    let id = desk.finished_build();
    desk.os.set_build_state(&id, BuildState::Working).unwrap();
    desk.os.write_build_file(&id, "extra.lua", "x = 1").unwrap();
    let problems = vec!["the button `Go` does nothing".to_string()];
    desk.check(&id, Report { problems: problems.clone(), ..passed() });
    let error = desk.os.set_build_state(&id, BuildState::Ready).unwrap_err();
    assert!(error.to_string().contains(&problems[0]), "{error}");
    // The report about an older version.
    desk.os.take_report(&id, desk.build(&id).version - 1, passed());
    assert_eq!(desk.build(&id).checks.unwrap().problems, problems);
    let installed = BuildState::Installed { app: "x".into() };
    assert!(desk.os.set_build_state(&id, installed).is_err());

    desk.check(&id, passed());
    desk.os.set_build_state(&id, BuildState::Ready).unwrap();
    // Nobody works on it, so nobody can change it behind the person's back.
    assert!(desk.os.write_build_file(&id, "main.lua", "x").is_err());
    // A second check of the same code found something after all.
    desk.check(&id, Report { problems, ..passed() });
    assert!(matches!(desk.build(&id).state, BuildState::Stopped { .. }));
}

#[test]
fn the_checks_run_in_the_background_and_bring_a_report() {
    let mut desk = TestDesk::new();
    let id = desk.os.start_build("Diary", "", None).unwrap();
    desk.os.write_build_file(&id, "main.lua", MAIN).unwrap();
    let version = desk.os.check_build(&id, None).unwrap();
    assert_eq!((version, desk.build(&id).checks), (2, None));
    assert!(desk.os.run_until_idle(std::time::Duration::from_secs(60)));
    assert!(desk.build(&id).checks.is_some());
}

#[test]
fn an_empty_file_is_planned_and_not_written_yet() {
    let mut desk = TestDesk::new();
    let id = desk.os.start_build("Diary", "", None).unwrap();
    desk.os.write_build_file(&id, "views.lua", "").unwrap();
    desk.os.write_build_file(&id, "main.lua", "a\nb").unwrap();
    assert_eq!(parts(&desk.build(&id)), [("views.lua", 0), ("main.lua", 2)]);
}

#[test]
fn builds_are_there_after_a_restart_and_unfinished_work_has_stopped() {
    let mut desk = TestDesk::new();
    let ready = desk.finished_build();
    desk.os.set_build_summary(&ready, "Write every day.").unwrap();
    desk.os.set_build_run(&ready, Some("run-1".into())).unwrap();
    desk.now.set(desk.now.get() + 5);
    let working = desk.os.start_build("Diary!", "Another one", None).unwrap();
    assert_eq!(working, "diary-2");
    let folder = desk.folder.path().join("builds");
    // What is no build, or can't be read any more, stops nothing and stays as it is.
    for (path, text) in [("odd/build.json", "{"), ("diary-3/notes.txt", ""), ("file", "")] {
        fs::create_dir_all(folder.join(path).parent().unwrap()).unwrap();
        fs::write(folder.join(path), text).unwrap();
    }

    let next = Projects::open(folder.clone());
    let ids: Vec<&str> = next.iter().map(|project| project.build.id.as_str()).collect();
    assert_eq!(ids, [&working, &ready], "the latest first");
    let (stored, before) = (next.get(&ready).unwrap(), desk.os.builds.get(&ready).unwrap());
    assert_eq!((&stored.build, &stored.files), (&before.build, &before.files));
    let why = "a restart interrupted this".to_string();
    assert_eq!(next.get(&working).unwrap().build.state, BuildState::Stopped { why });
    // The folder of a build that can't be read is taken.
    assert_eq!(desk.os.start_build("diary", "", None).unwrap(), "diary-4");
    assert_eq!(fs::read_to_string(folder.join("odd/build.json")).unwrap(), "{");
}

#[test]
fn a_link_leads_no_file_of_a_build_outside() {
    let mut desk = TestDesk::new();
    desk.write("secret.lua", "secret");
    let id = desk.os.start_build("Diary", "", None).unwrap();
    let (home, code) =
        (desk.folder.path().join("home"), desk.folder.path().join("builds/diary/code"));
    link_folder(&home, code.join("samples")).unwrap();
    link_file(home.join("secret.lua"), code.join("secret.lua")).unwrap();
    assert!(desk.os.write_build_file(&id, "samples/secret.lua", "x").is_err());
    assert_eq!(desk.read("secret.lua").as_deref(), Some("secret"));
    let next = Projects::open(desk.folder.path().join("builds"));
    assert!(next.get(&id).unwrap().files.is_empty());
}

#[test]
fn a_removed_build_goes_to_the_trash_with_its_trial() {
    let mut desk = TestDesk::new();
    let id = desk.finished_build();
    desk.try_it(&id);
    desk.os.set_build_state(&id, BuildState::Working).unwrap();
    let remove = |desk: &mut TestDesk| {
        let payload = json!({ "build": "diary" });
        desk.send(os_core::Actor::Human, "desktop", "os.remove_build", payload)
    };
    let error = remove(&mut desk).unwrap_err();
    assert!(error.to_string().contains("still works on it"), "{error}");
    desk.os.set_build_state(&id, BuildState::Stopped { why: "enough".into() }).unwrap();
    remove(&mut desk).unwrap();
    let info = desk.os.system_info();
    assert_eq!((info.builds, info.windows, info.changes), (vec![], vec![], vec![]));
    let trash = desk.folder.path().join("builds/.trash/diary");
    assert_eq!(fs::read_to_string(trash.join("code/main.lua")).unwrap(), MAIN);
    assert!(remove(&mut desk).unwrap_err().to_string().contains("no build `diary`"));
    // The next one gets a name that nobody had, so the old conversation is not about it.
    assert_eq!(desk.finished_build(), "diary-2");
    desk.person("desktop", "os.remove_build", json!({ "build": "diary-2" }));
    assert!(Projects::open(desk.folder.path().join("builds")).iter().next().is_none());
    // A check that ends now has nobody to tell.
    desk.os.take_report("diary", 1, passed());
}
