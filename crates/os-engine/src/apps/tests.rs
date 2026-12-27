//! Uses the built-in apps and the Lua apps together in the real runtime, the way a person
//! would: only through widgets that are on the screen.

mod activity;
mod agent_page;
mod agents;
mod builds;
mod chat;
mod chat_rules;
mod connections_page;
mod copies;
mod display_page;
mod drawer;
mod everyday;
mod everyday_bin;
mod everyday_icons;
mod finding;
mod mail;
mod mail_agents;
mod mail_guests;
mod mail_hints;
mod mail_letters;
mod mail_limits;
mod mail_office;
mod mail_order;
mod mail_port;
mod mail_post;
mod mail_privacy;
mod mail_problems;
mod mail_reading;
mod mail_saving;
mod mail_setup;
mod mail_writing;
mod notes;
mod pipes;
mod private;
mod programs;
mod scheduled;
mod shortcuts_page;
mod system_apps;
mod terminal;
mod themes;
mod usage;
mod viewer;

use std::cell::Cell;
use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use os_core::{
    Actor, Brain, Desktop, IconName, InMemoryEventStore, Interaction, LinkText, Message,
    OpenedPicture, OsError, Own, Picture, Reading, Share, UiNode,
};
use serde_json::{Value, json};

use super::add_built_in;
use crate::desktop::BAR_ID;
use crate::effects::test_shell::{Sleeper, by_system, wait_for_the_end};
use crate::lua::{find_apps, load};
use crate::registry::Registry;
use crate::runtime::{Runtime, RuntimeConfig};

const BUSY: Reading = Reading {
    processor: 42.0,
    processors: 8,
    memory_used: 6_100_000_000,
    memory_total: 16_000_000_000,
    disk_used: 0,
    disk_total: 0,
    own: Own {
        salmos: Share { processor: 3.2, memory: 212_000_000 },
        browser: Some(Share { processor: 11.0, memory: 1_300_000_000 }),
        others: None,
    },
};

struct Desk {
    os: Runtime,
    now: Rc<Cell<u64>>,
    /// The workspace.
    home: std::path::PathBuf,
    folder: tempfile::TempDir,
}

/// Opens the OS on a workspace with these files.
fn desk(files: &[(&str, &str)]) -> Desk {
    desk_with(files, None)
}

fn desk_with(files: &[(&str, &str)], brain: Option<Box<dyn Brain>>) -> Desk {
    desk_from(files, |config| config.brain = brain)
}

/// The same with something else in it, such as a store.
fn desk_from(files: &[(&str, &str)], change: impl FnOnce(&mut RuntimeConfig)) -> Desk {
    let folder = tempfile::tempdir().unwrap();
    let home = folder.path().join("home");
    for (path, content) in files {
        let path = home.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, content).unwrap();
    }
    let mut registry = Registry::new();
    add_built_in(&mut registry);
    let (lua_apps, problems) =
        find_apps(Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../apps")));
    assert_eq!(problems, []);
    for (info, make) in lua_apps {
        registry.add(info, make, false);
    }
    let now = Rc::new(Cell::new(1_000_000));
    let clock = now.clone();
    let themes = [("salmon", "Salmon"), ("studio", "Studio"), ("win95", "Windows 95")];
    let mut config = RuntimeConfig {
        store: Box::new(InMemoryEventStore::default()),
        workspace: home.clone(),
        drawer: folder.path().join("drawer"),
        builds: folder.path().join("builds"),
        fits: None,
        registry,
        from_source: |id, source| Ok(Box::new(load(id, source)?)),
        themes: themes.map(|(id, name)| (id.into(), name.into())).to_vec(),
        clock: Box::new(move || clock.get()),
        brain: None,
        ambient: false,
        browser: None,
        link_reader: None,
        theme_shelf: None,
        pictures: Some(Arc::new(open_picture)),
        secrets: None,
        services: None,
        mail: None,
        chat: None,
        gauge: Some(Box::new(|| Some(BUSY))),
        agents: None,
    };
    change(&mut config);
    let os = Runtime::new(config).unwrap();
    Desk { os, now, home, folder }
}

/// A file with the text `3` is a document with three pages, and every page is one pixel.
fn open_picture(path: &Path, page: usize) -> Result<OpenedPicture, OsError> {
    let text = std::fs::read_to_string(path).unwrap();
    let pages = text.parse().map_err(|_| OsError::File("this file is broken".into()))?;
    let picture = Picture { w: 1, h: 1, pixels: vec![page as u32] };
    Ok(OpenedPicture { picture, page, pages, width: 640, height: 480 })
}

impl Desk {
    /// Uses a widget that is on the screen now. Every action comes some seconds after the last.
    #[track_caller]
    fn act(&mut self, window: &str, widget: &str, interaction: Interaction) {
        let node = self.window(window);
        let found = node.find(widget);
        assert!(found.is_some(), "`{window}` has no widget `{widget}`: {node:?}");
        let is_disabled = matches!(found, Some(UiNode::Button { disabled: true, .. }));
        assert!(!is_disabled, "`{widget}` is disabled");
        self.now.set(self.now.get() + 5000);
        self.os.dispatch(interaction.into_message(Actor::Human, window, widget)).unwrap();
    }

    #[track_caller]
    fn click(&mut self, window: &str, widget: &str) {
        self.act(window, widget, Interaction::Click);
    }

    #[track_caller]
    fn write(&mut self, window: &str, widget: &str, text: &str) {
        self.act(window, widget, Interaction::Type(text.into()));
    }

    /// Lets time go by, and what waited for it happen.
    fn pause(&mut self, ms: u64) {
        self.now.set(self.now.get() + ms);
        self.os.tick();
    }

    #[track_caller]
    fn os(&mut self, msg_type: &str, payload: Value) {
        self.os.dispatch(Message::new(Actor::Human, "desktop", msg_type, payload)).unwrap();
    }

    fn open(&mut self, app: &str) {
        self.os("os.open", json!({ "app": app }));
    }

    /// Chooses the item of a menu or list by its text.
    #[track_caller]
    fn choose(&mut self, window: &str, widget: &str, label: &str) {
        let items = self.items(window, widget);
        let index = items.iter().position(|item| item.trim_start_matches(['•', ' ']) == label);
        let index = index.unwrap_or_else(|| panic!("no `{label}` in {items:?}"));
        self.act(window, widget, Interaction::Pick(index));
    }

    /// The labels of a menu or list, or the first column of a table.
    #[track_caller]
    fn items(&mut self, window: &str, widget: &str) -> Vec<String> {
        match self.window(window).find(widget) {
            Some(UiNode::Menu { items, .. } | UiNode::List { items, .. }) => items.clone(),
            Some(UiNode::Select { options, .. }) => options.clone(),
            Some(UiNode::Table { rows, .. }) => rows.iter().map(|row| row[0].clone()).collect(),
            other => panic!("`{widget}` has no items: {other:?}"),
        }
    }

    #[track_caller]
    fn double_click(&mut self, file: &str) {
        let row = self.items("files", "pick").iter().position(|name| name == file).unwrap();
        self.act("files", "pick", Interaction::Pick(row));
        self.act("files", "pick", Interaction::Open(row));
    }

    /// Answers the question on the screen.
    #[track_caller]
    fn answer(&mut self, msg_type: &str) {
        let Some(UiNode::Permission { id, .. }) = self.os.desktop().questions.into_iter().next()
        else {
            panic!("there is no question")
        };
        self.os(msg_type, json!({ "arg": id }));
    }

    /// Runs a command in the terminal and waits for it.
    #[track_caller]
    fn run(&mut self, command: &str) {
        self.act("terminal", "line", Interaction::Submit(command.into()));
        assert!(self.os.run_until_idle(Duration::from_secs(20)));
    }

    /// Everything in a window as text, to look for words.
    #[track_caller]
    fn text(&mut self, window: &str) -> String {
        serde_json::to_string(&self.window(window)).unwrap()
    }

    #[track_caller]
    fn window(&mut self, id: &str) -> UiNode {
        let Desktop { bar, windows, .. } = self.os.desktop();
        if id == BAR_ID {
            return bar.unwrap();
        }
        windows.into_iter().find(|window| window.id() == Some(id)).unwrap()
    }

    fn model(&self, window: &str) -> Value {
        self.os.app(window).unwrap().state_json()
    }

    fn file(&self, path: &str) -> Option<String> {
        std::fs::read_to_string(self.home.join(path)).ok()
    }
}

#[test]
fn a_file_opens_in_notes_and_an_edit_can_be_undone() {
    let mut desk = desk(&[("docs/plan.txt", "one")]);
    desk.open("files");
    desk.double_click("docs");
    assert_eq!(desk.items("files", "pick"), ["plan.txt"]);
    desk.double_click("plan.txt");
    assert_eq!(desk.os.desktop().focused.as_deref(), Some("notes"));
    assert_eq!(desk.model("notes")["body"], "one");

    desk.write("notes", "body", "two");
    desk.pause(1000);
    assert_eq!(desk.file("docs/plan.txt").unwrap(), "two");
    assert_eq!(desk.model("files")["preview"], "two", "the preview follows the file");

    desk.os("os.undo", json!({}));
    assert_eq!(desk.file("docs/plan.txt").unwrap(), "one");
    assert_eq!(desk.model("files")["preview"], "one");
    assert_eq!(desk.model("notes")["body"], "one", "what is saved is what is on the page");
}

#[test]
fn files_shows_the_folder_and_looks_inside_text_files_only() {
    let mut desk = desk(&[("docs/plan.txt", "one"), ("b.png", "\u{1}"), ("c.txt", "words")]);
    desk.open("files");
    assert!(desk.text("files").contains(r#""title":"Files""#));
    let has_preview = |desk: &mut Desk| desk.window("files").find("preview").is_some();
    let Some(UiNode::Table { icons, .. }) = desk.window("files").find("pick").cloned() else {
        panic!("no table")
    };
    assert_eq!(icons, [IconName::Folder, IconName::Picture, IconName::File]);
    for (row, is_shown) in [(0, false), (2, true), (1, false)] {
        desk.act("files", "pick", Interaction::Pick(row));
        assert_eq!(has_preview(&mut desk), is_shown, "row {row}");
    }
    desk.double_click("docs");
    assert!(desk.text("files").contains(r#""title":"docs""#));
    desk.click("files", "up");
    assert_eq!(desk.items("files", "pick"), ["docs", "b.png", "c.txt"]);
}

#[test]
fn files_open_in_the_same_notes_window_without_losing_words() {
    let mut desk = desk(&[("a.txt", "a"), ("b.txt", "b")]);
    desk.open("files");
    desk.double_click("a.txt");
    desk.write("notes", "body", "my words");
    desk.double_click("b.txt");
    assert_eq!(desk.os.desktop().windows.len(), 2);
    assert_eq!(desk.model("notes")["body"], "b");
    assert_eq!(desk.file("a.txt").unwrap(), "my words");
}

#[test]
fn deleting_is_for_the_bin_and_undo_brings_the_file_back() {
    let mut desk = desk(&[("a.txt", "a"), ("b.txt", "b")]);
    desk.open("files");
    desk.act("files", "pick", Interaction::Pick(1));
    desk.click("files", "delete");
    assert!(desk.os.desktop().questions.is_empty(), "it is in the bin");
    assert_eq!(desk.items("files", "pick"), ["a.txt"]);
    assert_eq!(desk.model("files")["selected"], json!(["a.txt"]), "the next one");

    desk.act("files", "pick", Interaction::Pick(0));
    desk.os("os.undo", json!({}));
    assert_eq!(desk.items("files", "pick"), ["a.txt", "b.txt"], "undo is about files");
    assert_eq!(desk.model("files")["selected"], json!(["a.txt"]), "and not about what was clicked");
}

#[test]
fn a_new_file_gets_a_free_name() {
    let mut desk = desk(&[("a.txt", "keep me")]);
    desk.open("files");
    desk.click("files", "new_file");
    for refused in ["", "a.txt", "x/y.txt", ".."] {
        desk.act("files", "name", Interaction::Submit(refused.into()));
        assert_eq!(desk.items("files", "pick"), ["a.txt"], "{refused:?}");
    }
    desk.act("files", "name", Interaction::Submit("b.txt".into()));
    assert_eq!(desk.items("files", "pick"), ["a.txt", "b.txt"]);
    assert_eq!(desk.model("files")["selected"], json!(["b.txt"]));
    assert_eq!(desk.file("a.txt").unwrap(), "keep me");
}

#[test]
fn files_shows_no_error_for_pictures_and_survives_a_lost_folder() {
    let mut desk = desk(&[("photo.png", "\u{1}"), ("docs/plan.txt", "one")]);
    desk.open("files");
    desk.double_click("photo.png");
    assert!(desk.window("files").find("os.dismiss_error").is_none());

    desk.double_click("docs");
    std::fs::remove_dir_all(desk.home.join("docs")).unwrap();
    desk.open("terminal");
    desk.run("true");
    assert_eq!(desk.items("files", "pick"), ["photo.png"]);
}

#[test]
fn notes_and_todo_load_when_they_open_and_follow_their_files() {
    let mut desk = desk(&[("notes/a.txt", "a"), ("todo.txt", "[ ] milk\n[x] bread\n")]);
    desk.open("notes");
    desk.open("todo");
    assert_eq!(desk.model("notes")["files"], json!(["a.txt"]));
    assert_eq!(desk.model("todo")["tasks"].as_array().unwrap().len(), 2);

    desk.act("notes", "pick", Interaction::Pick(0));
    desk.open("terminal");
    desk.run("echo new > notes/a.txt; echo b > notes/b.txt; rm todo.txt");
    assert_eq!(desk.model("notes")["body"], "new\n");
    assert_eq!(desk.model("notes")["files"], json!(["a.txt", "b.txt"]));
    assert_eq!(desk.model("todo")["tasks"], json!([]));

    desk.write("notes", "body", "my words");
    std::fs::write(desk.home.join("notes/a.txt"), "other").unwrap();
    desk.os.announce_changed_files();
    desk.os.settle().unwrap();
    assert_eq!(desk.model("notes")["body"], "my words", "unsaved text is never replaced");
}

#[test]
fn the_taskbar_has_a_button_for_each_window() {
    let mut desk = desk(&[]);
    desk.choose(BAR_ID, "salmos", "Notes");
    desk.choose(BAR_ID, "salmos", "To-do");
    let front = |desk: &mut Desk| {
        let bar = desk.window(BAR_ID);
        let mut buttons = bar.children();
        buttons.retain(|button| matches!(button, UiNode::Button { active: true, .. }));
        buttons.iter().filter_map(|button| button.id()).map(String::from).collect::<Vec<_>>()
    };
    assert_eq!(front(&mut desk), ["window:todo"]);
    desk.click(BAR_ID, "window:notes");
    assert_eq!(front(&mut desk), ["window:notes"]);
    desk.click(BAR_ID, "window:notes");
    assert_eq!(front(&mut desk), ["window:todo"], "a click on the front one puts it away");
    assert_eq!(desk.os.desktop().windows.len(), 1);
    desk.click(BAR_ID, "window:notes");
    assert_eq!(desk.os.desktop().windows.len(), 2);
}

#[test]
fn the_bar_opens_a_system_app_only_once() {
    let mut desk = desk(&[]);
    desk.choose(BAR_ID, "salmos", "About SalmOS");
    assert_eq!(desk.model("settings")["tab"], 6);
    desk.choose(BAR_ID, "salmos", "History");
    desk.choose(BAR_ID, "salmos", "Settings");
    assert_eq!(desk.model("settings")["tab"], 0);
    let desktop = desk.os.desktop();
    assert_eq!((desktop.windows.len(), desktop.focused.as_deref()), (2, Some("settings")));
}

#[test]
fn the_taskbar_says_what_undo_and_redo_do() {
    let mut desk = desk(&[]);
    let tips = |desk: &mut Desk| {
        let bar = desk.window(BAR_ID);
        let tip = |id| match bar.find(id) {
            Some(UiNode::Button { tip, disabled, .. }) => (tip.clone(), *disabled),
            other => panic!("no button: {other:?}"),
        };
        [tip("undo"), tip("redo")].map(|(tip, off)| if off { format!("({tip})") } else { tip })
    };
    assert_eq!(tips(&mut desk), ["(Nothing to undo)", "(Nothing to redo)"]);
    desk.open("todo");
    desk.act("todo", "draft", Interaction::Type("milk".into()));
    assert_eq!(tips(&mut desk), ["Undo To-do: typed in draft", "(Nothing to redo)"]);
    desk.os.dispatch(Message::new(Actor::Human, "todo", "os.close", json!({}))).unwrap();
    assert_eq!(tips(&mut desk), ["Undo Closed To-do", "(Nothing to redo)"]);
    desk.click(BAR_ID, "undo");
    assert_eq!(desk.model("todo")["draft"], "milk");
    assert_eq!(tips(&mut desk), ["Undo To-do: typed in draft", "Redo Closed To-do"]);
    desk.click(BAR_ID, "redo");
    assert!(desk.os.desktop().windows.is_empty());
}

#[test]
fn a_note_that_was_saved_is_still_saved_after_undo_and_redo() {
    let mut desk = desk(&[("notes/a.txt", "a")]);
    desk.open("notes");
    desk.write("notes", "body", "my words");
    desk.act("notes", "pick", Interaction::Pick(0));
    assert_eq!(desk.model("notes")["body"], "a");
    desk.os("os.undo", json!({}));
    let model = desk.model("notes");
    assert_eq!((&model["body"], &model["changed"]), (&json!("my words"), &json!(true)));
    assert_eq!(desk.file("notes/my words.txt"), None);
    desk.os("os.redo", json!({}));
    let model = desk.model("notes");
    assert_eq!((&model["body"], &model["changed"]), (&json!("a"), &json!(false)));
    assert_eq!(desk.file("notes/my words.txt").unwrap(), "my words");
}

#[test]
fn a_failed_save_keeps_the_text_in_notes() {
    let mut desk = desk(&[("notes/a.txt", "a")]);
    desk.open("notes");
    // No file can be written where a folder is.
    std::fs::create_dir(desk.home.join("notes/plan.txt")).unwrap();
    desk.write("notes", "title", "plan");
    desk.write("notes", "body", "my words");
    desk.act("notes", "pick", Interaction::Pick(0));
    desk.os("os.open", json!({ "app": "files" }));
    desk.os.announce_changed_files();
    desk.os.settle().unwrap();
    let model = desk.model("notes");
    assert_eq!((&model["body"], &model["changed"]), (&json!("my words"), &json!(true)));
    assert!(desk.window("notes").find("os.dismiss_error").is_some());
}

#[test]
fn an_agent_can_patch_every_built_in_app() {
    let patch = "local old = view
        function view(m, default)
          local tree = old(m, default)
          table.insert(tree.children, Button { id = 'hello', label = 'Hello' })
          return tree
        end";
    for app in ["files", "terminal", "history", "usage", "settings"] {
        let mut desk = desk(&[("a.txt", "a")]);
        desk.open(app);
        desk.os.patch_app(Actor::Agent("claude".into()), app, patch).unwrap();
        desk.click(app, "hello");
        desk.os("os.undo", json!({}));
        assert!(desk.window(app).find("hello").is_none(), "{app}");
        desk.os("os.redo", json!({}));
        assert!(desk.window(app).find("hello").is_some(), "{app}");
    }
}

#[test]
fn an_agent_can_patch_the_taskbar() {
    let mut desk = desk(&[]);
    let patch = |target: &str| {
        format!(
            "local old = view
             function view(m, default)
               local window = old(m, default)
               table.insert(window.{target}, Button {{ id = 'hello', label = 'Hello' }})
               return window
             end"
        )
    };
    let agent = Actor::Agent("claude".into());
    let lost = desk.os.patch_app(agent.clone(), BAR_ID, &patch("children")).unwrap_err();
    assert!(lost.to_string().contains("children[1].children"), "{lost}");
    desk.os.patch_app(agent, BAR_ID, &patch("children[1].children")).unwrap();
    assert!(desk.window(BAR_ID).find("hello").is_some());

    // The code behind the buttons could be the agent's now, so a person has to agree.
    desk.click(BAR_ID, "undo");
    desk.answer("os.deny");
    assert!(desk.window(BAR_ID).find("hello").is_some());
    desk.click(BAR_ID, "undo");
    desk.answer("os.permit");
    assert!(desk.window(BAR_ID).find("hello").is_none());
    desk.click(BAR_ID, "redo");
    assert!(desk.window(BAR_ID).find("hello").is_some());
    desk.os("os.undo", json!({}));
    desk.click(BAR_ID, "redo");
    assert!(desk.window(BAR_ID).find("hello").is_some(), "the original bar needs no permission");
}
