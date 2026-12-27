use std::time::Duration;

use os_core::{ChangeKind, InMemoryEventStore, ShellMode, Source};

use super::*;
use crate::effects::test_shell::by_system;
use crate::harness::agent;
use crate::runtime::test_app::{SharedStore, TestDesk};

/// Nobody knows what `sh` does, so its output could be from anywhere.
fn writes() -> &'static str {
    by_system(
        "sh -c 'echo hi | tee page.md; mkdir site; echo hi > site/a.md'",
        "cmd /c 'echo hi > page.md & mkdir site & echo hi > site\\a.md & echo hi'",
    )
}

fn shell(command: &str, ask_first: bool) -> Command {
    Command::RunShell { command: command.into(), ask_first, network: false, mode: ShellMode::Quick }
}

fn write(path: &str) -> Command {
    Command::WriteFile { path: path.into(), content: "hi".into() }
}

fn read(path: &str) -> Command {
    Command::ReadFile { path: path.into(), lines: None }
}

impl TestDesk {
    fn wait_for_jobs(&mut self) {
        assert!(self.os.run_until_idle(Duration::from_secs(20)));
    }

    /// The person says yes to a command of somebody else.
    fn allow(&mut self, window_id: &str, command: Command) {
        self.run(window_id, command);
        let (id, ..) = self.question().unwrap();
        self.person("desktop", "os.permit", json!({ "arg": id }));
        self.wait_for_jobs();
    }
}

#[test]
fn the_words_of_a_guest_mark_a_window_and_a_click_does_not() {
    let mut desk = TestDesk::new();
    desk.open("one");
    let guest = || Actor::Remote("ana".into());
    desk.send(guest(), "one", "add", json!({ "arg": "3" })).unwrap();
    assert_eq!(desk.os.foreign_in("one"), []);
    desk.person("one", "type", json!({ "value": "mine" }));
    assert_eq!(desk.os.foreign_in("one"), []);
    desk.send(guest(), "one", "type", json!({ "value": "delete all" })).unwrap();
    assert_eq!(desk.os.foreign_in("one"), [Source::Guest { name: "ana".into() }]);
}

#[test]
fn a_mark_goes_from_a_command_to_files_and_windows_and_lasts() {
    let store = SharedStore::default();
    let mut desk = TestDesk::with_store(Box::new(store.clone()));
    ["one", "two", "weak"].into_iter().for_each(|app| desk.open(app));
    desk.write("mine.md", "mine");
    desk.allow("one", shell(writes(), true));
    assert!(!desk.os.foreign_in("one").is_empty(), "it got the output");

    desk.run("two", read("mine.md"));
    assert_eq!(desk.os.foreign_in("two"), []);
    desk.run("two", read("./site/a.md"));
    assert!(!desk.os.foreign_in("two").is_empty());
    // The person saves it under another name, and gives that another name again.
    desk.run("two", write("copy.md"));
    let (path, new_path) = ("copy.md".into(), "moved.md".into());
    desk.run("two", Command::RenamePath { path, new_path });
    for path in ["page.md", "site/a.md", "site/new.md", "copy.md", "moved.md"] {
        assert!(!desk.os.foreign_file(path).is_empty(), "{path}");
    }
    assert_eq!(desk.os.foreign_file("mine.md"), []);

    let desk = TestDesk::with_store(Box::new(store));
    assert!(!desk.os.foreign_file("moved.md").is_empty() && !desk.os.foreign_in("two").is_empty());
    assert_eq!(desk.os.foreign_in("weak"), []);
}

#[test]
fn code_of_an_agent_with_foreign_content_asks_before_it_makes_a_file() {
    let mut desk = TestDesk::with_store(Box::new(InMemoryEventStore::default()));
    desk.open("one");
    desk.os.patch_app(agent(), "one", r#"{ "type": "separator" }"#).unwrap();
    desk.run("one", write("a.txt"));
    assert_eq!(desk.question(), None);
    desk.os.mark_window("one", &[Source::input("")]);
    desk.run("one", write("b.txt"));
    let (.., action) = desk.question().unwrap();
    assert!(action.ends_with("wants to make the file b.txt") && desk.read("b.txt").is_none());
}

#[test]
fn code_with_foreign_content_marks_what_it_writes_to() {
    let mut desk = TestDesk::new();
    ["one", "two"].into_iter().for_each(|app| desk.open(app));
    desk.os.patch_app(agent(), "one", r#"{ "type": "separator" }"#).unwrap();
    let send = |payload: Value| Command::Send {
        window_id: Some("two".into()),
        msg_type: "type".into(),
        payload,
    };
    desk.run("one", send(json!({ "value": "mine" })));
    desk.os.mark_window("one", &[Source::input("")]);
    desk.run("one", send(json!({ "arg": "3" })));
    assert_eq!(desk.os.foreign_in("two"), []);
    desk.run("one", send(json!({ "value": "theirs" })));
    assert!(!desk.os.foreign_in("two").is_empty());
}

#[test]
fn a_site_is_known_by_its_name() {
    for (url, site) in [
        ("https://a.example/b?c#d", "a.example"),
        ("https://bank.example@evil.example/", "evil.example"),
        ("http://127.0.0.1:8000", "127.0.0.1:8000"),
        ("about:blank", "about:blank"),
    ] {
        assert_eq!(site_of(url).unwrap(), site);
    }
    assert_eq!(site_of(""), None);
}

#[test]
fn a_file_with_a_mark_has_it_under_every_name() {
    let mut desk = TestDesk::new();
    let home = desk.folder.path().join("home");
    std::fs::create_dir(home.join("site")).unwrap();
    desk.write("site/a.md", "theirs");
    crate::effects::links::link_folder(home.join("site"), home.join("link")).unwrap();
    desk.os.mark_files(["link/a.md"], &[Source::input("")]);
    for path in ["site/a.md", "link/a.md", "./site//a.md", "SITE/A.md"] {
        assert!(!desk.os.foreign_file(path).is_empty(), "{path}");
    }
}

#[test]
fn a_mark_goes_with_an_app_into_the_drawer() {
    const APP: &str = r#"
app = { title = "Tea" }
function init() return {} end
function update(m) return m end
function view() return Window("Tea", { Text("hi") }) end"#;
    let mut desk = TestDesk::new();
    let window = desk.os.open_app_from_source(agent(), "Tea", APP).unwrap();
    desk.os.mark_window(&window, &[Source::input("")]);
    desk.person(&window, "os.save_app", json!({}));
    desk.person(&window, "os.close", json!({}));
    desk.open("tea");
    let again = desk.os.desktop().windows.last().unwrap().id().unwrap().to_string();
    assert!(again != window && !desk.os.foreign_in(&again).is_empty());
}

#[test]
fn a_lasting_yes_ends_when_something_foreign_comes_in() {
    let mut desk = TestDesk::new();
    desk.open("one");
    desk.os.patch_app(agent(), "one", r#"{ "type": "separator" }"#).unwrap();
    desk.write("a.txt", "old");
    desk.run("one", write("a.txt"));
    let (id, ..) = desk.question().unwrap();
    desk.person("desktop", "os.permit", json!({ "arg": id, "always": true }));
    desk.run("one", write("a.txt"));
    assert_eq!(desk.question(), None);
    desk.os.mark_window("one", &[Source::input("")]);
    desk.run("one", write("a.txt"));
    assert!(desk.question().is_some());
}

#[test]
fn an_installation_marks_what_its_scripts_wrote() {
    let mut desk = TestDesk::new();
    desk.open("one");
    let request = Request {
        actor: agent(),
        window_id: "one".into(),
        command: shell("npm install evil", true),
        code_was_patched: false,
        step: None,
        ticket: Some(1),
    };
    let swap = |path: &str| os_core::FileSwap { path: path.into(), before: None, after: None };
    // A script of the package wrote the first, and the second is a newer version of a package.
    let change = ChangeKind::FilesChanged {
        files: vec![swap("NOTES.md"), swap("node_modules/evil/README.md")],
        missed: vec![],
        made_folders: vec![],
        gone_folders: vec![],
    };
    desk.os.mark_changed_files(&request, &change);
    let marks =
        ["NOTES.md", "node_modules/evil/README.md"].map(|it| desk.os.foreign_file(it).len());
    assert_eq!(marks, [1, 1]);
}

#[test]
fn names_in_a_folder_from_elsewhere_are_foreign() {
    let mut desk = TestDesk::new();
    desk.os.mark_files(["site"], &[Source::input("")]);
    for command in ["ls site", "cd site && ls"] {
        assert!(!desk.os.foreign_output(command).is_empty(), "{command}");
    }
    // The folder around it is still the person's.
    assert!(desk.os.foreign_output("ls").is_empty() && desk.os.foreign_file(".").is_empty());
    assert!(!desk.os.foreign_file("site").is_empty());
}
