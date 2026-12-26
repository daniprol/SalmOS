use std::time::Duration;

use os_core::{Actor, InMemoryEventStore, UiNode};

use super::*;
use crate::harness::{MockBrain, agent};
use crate::runtime::test_app::SharedStore;

fn trial_text(desk: &mut TestDesk) -> String {
    format!("{:?}", desk.window(TRIAL))
}

#[test]
fn a_trial_starts_with_the_samples_and_keeps_what_the_app_does_there() {
    let mut desk = TestDesk::new();
    let id = desk.finished_build();
    desk.try_it(&id);
    assert_eq!(desk.os.desktop().trials, [TRIAL]);
    assert_eq!(desk.model(TRIAL)["files"], json!(["plan.txt"]), "it got `files_changed`");
    desk.go("create");
    assert_eq!(desk.heard(), "file_written");
    assert_eq!(desk.model(TRIAL)["files"], json!(["new", "plan.txt"]), "and again");
    assert_eq!(desk.practice_file("new/deep.txt").as_deref(), Some("new"));

    // The same window, with everything in it.
    desk.open("one");
    desk.try_it(&id);
    let info = desk.os.system_info();
    assert_eq!(info.windows.iter().filter(|it| it.focused).count(), 1);
    assert_eq!((info.windows.len(), info.windows[1].id.as_str()), (2, TRIAL));
    assert!(!info.windows[1].unsaved, "the drawer has nothing to offer for it");
    assert_eq!(desk.model(TRIAL)["files"], json!(["new", "plan.txt"]));

    // And a fresh start after it was closed.
    desk.person(TRIAL, "os.close", json!({}));
    desk.try_it(&id);
    assert_eq!(desk.model(TRIAL)["files"], json!(["plan.txt"]));
}

#[test]
fn messages_timers_and_errors_of_the_app_itself_work_as_usual() {
    let mut desk = TestDesk::new();
    let id = desk.finished_build();
    desk.try_it(&id);
    desk.go("itself");
    assert_eq!(desk.heard(), "told");
    desk.go("later");
    desk.now.set(desk.now.get() + 10);
    desk.os.tick();
    assert_eq!(desk.heard(), "rang");
    desk.go("error");
    assert!(trial_text(&mut desk).contains("I am lost"));
    let error = desk.send(Actor::Human, TRIAL, "os.fix", json!({})).unwrap_err();
    assert!(error.to_string().contains("no agent is connected"), "{error}");
    assert!(trial_text(&mut desk).contains("I am lost"), "the error is still there");
    desk.person(TRIAL, "os.dismiss_error", json!({}));
    assert!(!trial_text(&mut desk).contains("I am lost"));
}

#[test]
fn a_new_version_takes_over_the_open_trial_with_its_data() {
    let mut desk = TestDesk::new();
    let id = desk.finished_build();
    desk.try_it(&id);
    desk.person(TRIAL, "text", json!({ "value": "Dear diary" }));
    desk.go("create");
    desk.change_main(&id, r#"Window("Diary""#, r#"Window("Journal""#);
    assert!(trial_text(&mut desk).contains("title: \"Diary\""), "not before it was checked");
    desk.check(&id, passed());
    let window = trial_text(&mut desk);
    assert!(window.contains("title: \"Journal\"") && window.contains("Dear diary"), "{window}");
    assert_eq!(desk.practice_file("new/deep.txt").as_deref(), Some("new"));

    // This one starts, but it can't show the old data.
    desk.change_main(&id, r#"text = "" }"#, r#"text = "", pages = { { "a" } } }"#);
    desk.check(&id, passed());
    assert_eq!(desk.model(TRIAL)["pages"], json!([["a"]]), "a new field is no problem");
    desk.change_main(&id, "pages = { { \"a\" } }", "pages = { first = { name = 'a' } }");
    let label = r#"Button("go", m.pages.first.name)"#;
    desk.os.edit_build_file(&id, "main.lua", r#"Button("go", "Go")"#, label).unwrap();
    desk.check(&id, passed());
    assert_eq!(desk.model(TRIAL)["text"], "", "so it began again");

    // A version that doesn't start leaves the trial alone.
    desk.change_main(&id, "function init()", "function init(");
    desk.check(&id, Report::crashed("broken".into()));
    assert!(trial_text(&mut desk).contains("title: \"Journal\""));
    let build = json!({ "build": id });
    let error = desk.send(Actor::Human, "desktop", "os.try_build", build.clone()).unwrap_err();
    assert!(matches!(error, OsError::Lua(_)), "{error}");
    desk.person(TRIAL, "os.close", json!({}));
    assert!(desk.send(Actor::Human, "desktop", "os.try_build", build).is_err());
    assert_eq!(desk.os.desktop().trials, [""; 0]);
}

#[test]
fn a_trial_is_never_in_the_history() {
    let mut desk = TestDesk::new();
    let id = desk.finished_build();
    desk.open("one");
    desk.person("one", "add", json!({}));
    desk.person("desktop", "os.undo", json!({}));
    // Whatever happens in the trial, also by an agent, the person can still redo.
    desk.try_it(&id);
    desk.person(TRIAL, "text", json!({ "value": "x" }));
    desk.go("write");
    desk.send(agent(), TRIAL, "text", json!({ "value": "y" })).unwrap();
    assert_eq!(desk.model(TRIAL)["text"], "y");
    desk.send(agent(), TRIAL, "go", json!({ "value": "create" })).unwrap();
    assert_eq!(desk.heard(), "file_written");
    desk.send(agent(), TRIAL, "os.move", json!({ "x": 5, "y": 5 })).unwrap();
    desk.go("later");
    desk.now.set(desk.now.get() + 10);
    desk.os.tick();
    assert_eq!(desk.heard(), "rang");
    let theme = desk.send(agent(), TRIAL, "os.theme", json!({ "id": "win95" }));
    let error = theme.unwrap_err().to_string();
    assert!(error.contains("went back in the history"), "the desktop is not in the trial: {error}");
    desk.person(TRIAL, "os.close", json!({}));
    assert_eq!(desk.os.system_info().changes.len(), 1);
    desk.person("desktop", "os.redo", json!({}));
    assert_eq!(desk.model("one")["count"], 1);

    // Undo goes to the person's own work, and leaves an open trial alone.
    desk.try_it(&id);
    desk.person(TRIAL, "text", json!({ "value": "mine" }));
    desk.person("desktop", "os.undo", json!({}));
    assert_eq!(desk.model("one")["count"], 0);
    assert_eq!(desk.model(TRIAL)["text"], "mine");
}

#[test]
fn a_restart_ends_a_trial_with_its_timers() {
    let store = SharedStore::default();
    let mut desk = TestDesk::with_store(Box::new(store.clone()));
    let id = desk.finished_build();
    desk.open("one");
    desk.try_it(&id);
    desk.go("later");
    assert_eq!(desk.os.store().timers_of(TRIAL).unwrap().len(), 1);
    drop(desk);

    let mut desk = TestDesk::with_store(Box::new(store));
    let windows = desk.os.system_info().windows;
    assert_eq!(windows.iter().map(|it| it.id.as_str()).collect::<Vec<_>>(), ["one"]);
    assert_eq!(desk.os.store().timers_of(TRIAL).unwrap(), []);
    desk.now.set(desk.now.get() + 100);
    desk.os.tick();
    assert!(!format!("{:?}", desk.os.desktop()).contains("no window called"));
}

#[test]
fn nobody_changes_or_keeps_the_app_of_a_trial_as_if_it_were_installed() {
    let mut desk = TestDesk::new();
    let id = desk.finished_build();
    desk.try_it(&id);
    let patch = desk.os.patch_app(agent(), TRIAL, "x = 1").unwrap_err();
    let save = desk.send(Actor::Human, TRIAL, "os.save_app", json!({})).unwrap_err();
    for error in [patch, save] {
        assert!(error.to_string().contains("a trial of the build `diary`"), "{error}");
    }
    let error = desk.send(agent(), TRIAL, "os.close", json!({})).unwrap_err();
    assert!(error.to_string().contains("belongs to the person"), "{error}");
    for actor in [agent(), Actor::Remote("ana".into())] {
        for msg_type in ["os.try_build", "os.install_build", "os.remove_build"] {
            let payload = json!({ "build": id, "version": desk.build(&id).version });
            let result = desk.send(actor.clone(), "desktop", msg_type, payload);
            assert!(matches!(result, Err(OsError::Denied(_))), "{msg_type}");
        }
    }
    let UiNode::Window { title, .. } = desk.window(TRIAL) else { panic!("no window") };
    assert_eq!(title, "Diary");
}

/// Otherwise the button of a suggestion would send the agent to work on an app that it can't change.
#[test]
fn nobody_makes_suggestions_about_a_trial() {
    let brain = MockBrain::new(vec![]);
    let seen = brain.seen();
    let store = Box::new(InMemoryEventStore::default());
    let mut desk = TestDesk::with_brain(store, Some(Box::new(brain)));
    let looks = |desk: &mut TestDesk, window_id: &str, msg_type: &str| {
        desk.person(window_id, msg_type, json!({ "value": "x" }));
        desk.os.copied("a text").unwrap();
        desk.now.set(desk.now.get() + 5000);
        assert!(desk.os.run_until_idle(Duration::from_secs(10)));
        std::mem::take(&mut seen.lock().unwrap().events).len()
    };
    let on = json!({ "key": "clipboard", "value": true });
    desk.person("desktop", "os.setting", on);
    let main = MAIN.replace(r#", "desktop" }"#, " }");
    let id = desk.finished_build();
    desk.os.set_build_state(&id, BuildState::Working).unwrap();
    desk.os.write_build_file(&id, "main.lua", &main).unwrap();
    desk.try_it(&id);
    assert_eq!(looks(&mut desk, TRIAL, "text"), 0);
    desk.open("pad");
    assert_eq!(looks(&mut desk, "pad", "body"), 1);
}

#[test]
fn the_search_finds_the_installed_app_next_to_its_trial() {
    let mut desk = TestDesk::new();
    let id = desk.finished_build();
    desk.install(&id).unwrap();
    desk.try_it(&id);
    desk.os.search("diary");
    let found = desk.os.new_found().unwrap();
    let details: Vec<&str> = found.iter().map(|found| found.detail.as_str()).collect();
    assert_eq!(details[..2], ["Open window", "Your app"]);
}

#[test]
fn a_trial_of_a_new_version_has_a_copy_of_what_the_app_remembers() {
    let mut desk = TestDesk::new();
    let id = desk.finished_build();
    desk.change_main(&id, "app = {", "app = { remember = { \"text\" },");
    let sample = r#"{ "text": "made up" }"#;
    desk.os.write_build_file(&id, "samples/remembered.json", sample).unwrap();
    desk.try_it(&id);
    assert_eq!(desk.model(TRIAL)["text"], "made up");
    desk.check(&id, passed());
    desk.os.set_build_state(&id, BuildState::Ready).unwrap();
    desk.install(&id).unwrap();
    desk.person(TRIAL, "os.close", json!({}));

    desk.open("diary");
    assert_eq!(desk.model("diary")["text"], "", "practice data stay in the trial");
    // Only since the build has ended.
    let page = os_core::Source::Page { site: "a.example".into() };
    desk.os.mark_window("diary", std::slice::from_ref(&page));
    desk.person("diary", "text", json!({ "value": "from the person" }));
    desk.try_it(&id);
    let trial = desk.os.trial_of(&id).unwrap();
    assert_eq!(desk.os.foreign_in(&trial), [page]);
    assert_eq!(desk.model(&trial)["text"], "from the person");
    desk.person(&trial, "text", json!({ "value": "only a try" }));
    desk.person("diary", "os.close", json!({}));
    desk.open("diary");
    let window = desk.os.windows.iter().last().unwrap().id.clone();
    assert_eq!(desk.model(&window)["text"], "from the person");
}
