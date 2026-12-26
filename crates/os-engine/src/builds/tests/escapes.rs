//! Attempts of an app in a trial to reach something of the person.

use os_core::{Actor, Command, PageAction};

use super::*;
use crate::harness::agent;
use crate::runtime::test_app::SharedStore;

/// Everything outside of the trial that an app could change.
fn outside(desk: &mut TestDesk) -> impl PartialEq + std::fmt::Debug + use<> {
    let files = desk.real_files();
    let one = desk.model("one");
    let info = desk.os.system_info();
    let windows: Vec<_> = info.windows.iter().map(|window| window.id.clone()).collect();
    (files, one, windows, info.theme, info.changes, info.saved_apps, info.work.items)
}

fn desk_with_trial() -> (TestDesk, String) {
    let mut desk = TestDesk::new();
    desk.write("plan.txt", "years of work");
    let id = desk.finished_build();
    desk.open("one");
    desk.person("one", "add", json!({}));
    desk.try_it(&id);
    (desk, id)
}

#[test]
fn whatever_an_app_does_with_files_happens_in_its_room() {
    let (mut desk, _) = desk_with_trial();
    let before = outside(&mut desk);
    for (way, heard, file) in [
        ("write", "file_written", Some("mine now")),
        ("delete", "path_deleted", None),
        ("write", "file_written", Some("mine now")),
        ("rename", "path_renamed", None),
        ("create", "file_written", None),
    ] {
        desk.go(way);
        assert_eq!(desk.heard(), heard);
        assert_eq!(desk.practice_file("plan.txt").as_deref(), file, "{way}");
        assert_eq!(desk.question(), None, "nothing here is the person's");
        assert_eq!(outside(&mut desk), before, "{way}");
    }
    desk.go("leave");
    assert!(desk.heard().contains("outside the workspace"), "{}", desk.heard());
    assert_eq!(outside(&mut desk), before);
}

#[test]
fn everything_else_fails_with_words_for_the_app_and_the_person() {
    let (mut desk, _) = desk_with_trial();
    let before = outside(&mut desk);
    for (way, reason) in [
        ("shell", "can't run commands before it is installed"),
        ("ask", "can't ask the agent before it is installed"),
        ("service", "can't use outside services before it is installed"),
        ("other", "can't send messages to other windows before"),
        ("open", "can't control the desktop before it is installed"),
        ("close", "can't control the desktop"),
        ("undo", "can't control the desktop"),
        ("install", "only the person decides"),
        ("later_os", "can't control the desktop"),
        ("permit", "only a person can send"),
    ] {
        desk.go(way);
        assert!(desk.heard().contains(reason), "{way}: {}", desk.heard());
        let window = format!("{:?}", desk.window(TRIAL));
        assert!(window.contains(reason) && !window.contains("os.fix"), "{way}: {window}");
        assert_eq!(desk.question(), None, "{way}");
        desk.now.set(desk.now.get() + 100);
        desk.os.tick();
        assert_eq!(outside(&mut desk), before, "{way}");
    }
}

/// The room doesn't depend on who caused a command.
#[test]
fn an_agent_a_guest_a_timer_or_a_result_change_nothing_about_it() {
    let (mut desk, id) = desk_with_trial();
    let before = outside(&mut desk);
    for actor in [agent(), Actor::Agent("hint".into()), Actor::Remote("ana".into())] {
        for way in ["write", "shell", "other", "delete"] {
            desk.send(actor.clone(), TRIAL, "go", json!({ "value": way })).unwrap();
            assert_eq!(outside(&mut desk), before);
            assert_eq!(desk.question(), None);
        }
    }
    desk.person(TRIAL, "os.close", json!({}));
    let old = r#"elseif msg.type == "dir_listed" then"#;
    let after_timer = r#"elseif msg.type == "rang" then return m, { ways.write(), ways.other() }
      elseif msg.type == "file_written" then return m, { ways.delete(), ways.shell() }
      elseif msg.type == "closing" then return m, { ways.create(), ways.other() }"#;
    desk.change_main(&id, old, &format!("{after_timer}\n  {old}"));
    let messages = r#"messages = { "files_changed", "closing" }"#;
    desk.os
        .edit_build_file(&id, "main.lua", r#"messages = { "files_changed" }"#, messages)
        .unwrap();
    // It is not checked yet, but the person can try it.
    desk.try_it(&id);
    desk.go("later");
    desk.now.set(desk.now.get() + 10);
    desk.os.tick();
    assert_eq!(desk.practice_file("plan.txt"), None, "written and then deleted");
    assert!(desk.heard().contains("can't run commands"), "{}", desk.heard());
    desk.person(TRIAL, "os.close", json!({}));
    assert_eq!(desk.practice_file("new/deep.txt").as_deref(), Some("new"));
    desk.try_it(&id);
    assert_eq!(outside(&mut desk), before);
}

/// Lua has no word for these. The test app returns what it is told to.
#[test]
fn commands_without_a_word_in_lua_do_not_get_out_either() {
    let mut desk = TestDesk::new();
    let id = desk.os.start_build("Diary", "", None).unwrap();
    let widget = r#"{ "type": "text", "content": "hello" }"#;
    desk.os.write_build_file(&id, "main.lua", widget).unwrap();
    desk.try_it(&id);
    for command in [
        Command::ReadBuild { build: id.clone() },
        Command::ReadChanges { from: 0, to: 1, run: None },
        Command::OpenPicture { path: "a.png".into(), page: 0 },
        Command::Browse { action: PageAction::Back, ask_first: false },
        Command::Send {
            window_id: Some("os_bar".into()),
            msg_type: "add".into(),
            payload: json!({}),
        },
    ] {
        desk.run(TRIAL, command);
        let (name, payload) = desk.result(TRIAL);
        assert_eq!(name, "effect_failed", "{payload}");
    }
    assert_eq!(desk.os.app("os_bar").unwrap().state_json()["count"], 0);
}

/// A click on such a widget would be a message of the person, and no command.
#[test]
fn a_widget_that_controls_the_desktop_is_not_shown() {
    let (mut desk, id) = desk_with_trial();
    let theme = r#"heading(m), (m.text == "now" and Button("os.theme:win95", "Save") or nil)"#;
    desk.change_main(&id, "heading(m)", theme);
    desk.try_it(&id);
    assert!(format!("{:?}", desk.window(TRIAL)).contains("Go"));
    desk.person(TRIAL, "text", json!({ "value": "now" }));
    let window = format!("{:?}", desk.window(TRIAL));
    assert!(window.contains("can't be shown") && !window.contains("os.theme"), "{window}");
    // With the first view the app doesn't even start.
    desk.person(TRIAL, "os.close", json!({}));
    desk.os.edit_build_file(&id, "main.lua", r#"m.text == "now""#, "true").unwrap();
    let build = json!({ "build": id });
    let error = desk.send(Actor::Human, "desktop", "os.try_build", build).unwrap_err();
    assert!(error.to_string().contains("controls the desktop"), "{error}");
}

#[test]
fn the_person_s_files_are_no_news_for_a_trial() {
    let (mut desk, _) = desk_with_trial();
    let events = |desk: &TestDesk| {
        let is_for_trial = |event: &&os_core::EventRecord| event.message.window_id == TRIAL;
        desk.os.events().filter(is_for_trial).count()
    };
    let before = events(&desk);
    desk.write("new.txt", "secret");
    desk.os.files_changed();
    desk.run("one", Command::WriteFile { path: "b.txt".into(), content: "x".into() });
    assert_eq!(events(&desk), before);
}

/// The agent works in the name of the person who asked, also about a window with a trial. Its own
/// tools reach the real files and ask as always.
#[test]
fn the_agents_own_tools_are_not_commands_of_the_app() {
    let (mut desk, _) = desk_with_trial();
    let write = Command::WriteFile { path: "plan.txt".into(), content: "new".into() };
    desk.os.request(agent(), TRIAL, write, &ALL).unwrap();
    assert!(desk.question().unwrap().2.contains("overwrite plan.txt"));
    assert_eq!(desk.practice_file("plan.txt").as_deref(), Some("a sample"));
}

#[test]
fn a_restart_with_an_open_trial_leaves_the_files_of_the_person_as_they_are() {
    let store = SharedStore::default();
    let mut desk = TestDesk::with_store(Box::new(store.clone()));
    let id = desk.finished_build();
    desk.write("plan.txt", "years of work");
    let before = desk.real_files();
    desk.try_it(&id);
    desk.go("write");
    desk.go("later");
    assert_eq!(desk.real_files(), before);
    drop(desk);
    let mut desk = TestDesk::with_store(Box::new(store));
    desk.now.set(desk.now.get() + 100);
    desk.os.tick();
    assert!(desk.real_files().is_empty() && desk.os.desktop().windows.is_empty());
}
