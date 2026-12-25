//! Uses the apps in `apps/` the way a person would.

use std::path::Path;

use os_core::{Actor, App, AppState, ButtonKind, Command, Interaction, Message, UiNode};
use serde_json::{Value, json};

use super::app::{LuaApp, load};
use super::find_apps;

fn folder() -> &'static Path {
    Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../apps"))
}

fn open(id: &str) -> LuaApp {
    let source = std::fs::read_to_string(folder().join(format!("{id}.lua"))).unwrap();
    load(id, &source).unwrap()
}

/// Uses a widget, which must be in the window.
#[track_caller]
fn act(app: &mut LuaApp, widget: &str, interaction: Interaction) -> Vec<Command> {
    assert!(app.view().find(widget).is_some(), "there is no widget `{widget}`");
    let commands = app.update(interaction.into_message(Actor::Human, "w", widget));
    assert_healthy(app, &commands);
    commands
}

#[track_caller]
fn click(app: &mut LuaApp, widget: &str) -> Vec<Command> {
    act(app, widget, Interaction::Click)
}

#[track_caller]
fn type_text(app: &mut LuaApp, widget: &str, text: &str) {
    assert_eq!(act(app, widget, Interaction::Type(text.into())), []);
}

/// Answers a command, or tells the app that something happened.
#[track_caller]
fn reply(app: &mut LuaApp, msg_type: &str, payload: Value) -> Vec<Command> {
    let commands = app.update(Message::new(Actor::System, "w", msg_type, payload));
    assert_healthy(app, &commands);
    commands
}

#[track_caller]
fn assert_healthy(app: &LuaApp, commands: &[Command]) {
    assert!(!commands.iter().any(|c| matches!(c, Command::ReportError { .. })), "{commands:?}");
    let view = format!("{:?}", app.view());
    assert!(!view.contains("Lua error"), "{view}");
}

fn list(path: &str) -> Command {
    Command::ListDir { path: path.into() }
}

fn read(path: &str) -> Command {
    Command::ReadFile { path: path.into() }
}

fn write(path: &str, content: &str) -> Command {
    Command::WriteFile { path: path.into(), content: content.into() }
}

fn file(name: &str) -> Value {
    json!({ "name": name, "is_dir": false, "size": 1 })
}

#[test]
fn all_bundled_apps_load() {
    let (apps, problems) = find_apps(folder());
    assert_eq!(problems, []);
    let ids: Vec<_> = apps.iter().map(|(info, _)| info.id.as_str()).collect();
    assert_eq!(ids, ["calculator", "notes", "showcase", "todo"]);
}

/// The notes app with `a.txt` and `b.txt` in its list.
fn notes_with_files() -> LuaApp {
    let mut app = open("notes");
    assert_eq!(reply(&mut app, "files_changed", json!({})), [list(".")]);
    let root = [json!({ "name": "notes", "is_dir": true, "size": 0 }), file("welcome.txt")];
    let next = reply(&mut app, "dir_listed", json!({ "path": ".", "entries": root }));
    assert_eq!(next, [list("notes")]);
    let entries = [file("a.txt"), file("b.txt")];
    reply(&mut app, "dir_listed", json!({ "path": "notes", "entries": entries }));
    app
}

#[test]
fn notes_opens_and_edits_a_note() {
    let mut app = notes_with_files();
    assert_eq!(act(&mut app, "pick", Interaction::Pick(1)), [read("notes/b.txt")]);
    reply(&mut app, "file_read", json!({ "path": "notes/b.txt", "content": "old" }));
    assert!(matches!(
        app.view().find("pick"),
        Some(UiNode::List { items, selected_index: Some(1), .. }) if items == &["a", "b"]
    ));
    type_text(&mut app, "body", "new");
    assert_eq!(click(&mut app, "save"), [write("notes/b.txt", "new")]);
    assert_eq!(app.state_json()["changed"], true, "nobody knows yet whether it worked");
    reply(&mut app, "file_written", json!({ "path": "notes/b.txt" }));
    assert_eq!(app.state_json()["changed"], false);
}

#[test]
fn notes_never_loses_or_overwrites_text() {
    let mut app = notes_with_files();
    type_text(&mut app, "body", "Shopping: milk\nbread");
    let path = "notes/Shopping- milk.txt";
    let save = write(path, "Shopping: milk\nbread");
    assert_eq!(act(&mut app, "pick", Interaction::Pick(0)), [save]);
    let next = reply(&mut app, "file_written", json!({ "path": path }));
    assert_eq!(next, [read("notes/a.txt")], "the other note comes only after that");
    reply(&mut app, "file_read", json!({ "path": "notes/a.txt", "content": "a" }));

    assert_eq!(click(&mut app, "new"), []);
    type_text(&mut app, "title", "a");
    assert_eq!(click(&mut app, "new"), [write("notes/a 2.txt", "")]);
    reply(&mut app, "file_written", json!({ "path": "notes/a 2.txt" }));
    assert_eq!(app.state_json()["title"], "");
}

fn save_label(app: &LuaApp) -> String {
    match app.view().find("save") {
        Some(UiNode::Button { label, .. }) => label.clone(),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_new_title_makes_a_new_note_only_with_the_button_that_says_so() {
    let mut app = notes_with_files();
    let open = json!({ "path": "notes/a.txt", "content": "text" });
    reply(&mut app, "file_read", open.clone());
    type_text(&mut app, "title", "plan");
    assert_eq!(save_label(&app), "Save as new note");
    assert_eq!(click(&mut app, "new"), [], "a title alone is not a change to a.txt");

    reply(&mut app, "file_read", open.clone());
    type_text(&mut app, "title", "plan");
    type_text(&mut app, "body", "more text");
    assert_eq!(click(&mut app, "new"), [write("notes/a.txt", "more text")]);
    reply(&mut app, "file_written", json!({ "path": "notes/a.txt" }));

    reply(&mut app, "file_read", open);
    type_text(&mut app, "title", "plan");
    assert_eq!(click(&mut app, "save"), [write("notes/plan.txt", "text")]);
    reply(&mut app, "file_written", json!({ "path": "notes/plan.txt" }));
    assert_eq!(save_label(&app), "Save");
}

#[test]
fn notes_keeps_the_text_when_it_cannot_be_saved() {
    let mut app = notes_with_files();
    type_text(&mut app, "body", "my words");
    for next in ["new", "save", "pick"] {
        match next {
            "pick" => act(&mut app, next, Interaction::Pick(0)),
            _ => click(&mut app, next),
        };
        reply(&mut app, "effect_failed", json!({ "cmd": "write_file", "error": "disk full" }));
        let state = app.state_json();
        assert_eq!((&state["body"], &state["changed"]), (&json!("my words"), &json!(true)));
    }
    // A refresh, or an answer that comes too late, doesn't replace the text.
    let files = json!({ "path": "notes", "entries": [file("my words.txt")] });
    assert_eq!(reply(&mut app, "dir_listed", files), []);
    reply(&mut app, "file_read", json!({ "path": "notes/a.txt", "content": "other" }));
    assert_eq!(app.state_json()["body"], "my words");
}

#[test]
fn notes_deletes_only_after_the_person_agreed() {
    let mut app = notes_with_files();
    reply(&mut app, "file_read", json!({ "path": "notes/a.txt", "content": "text" }));
    assert_eq!(click(&mut app, "delete"), [Command::DeletePath { path: "notes/a.txt".into() }]);
    assert_eq!(app.state_json()["body"], "text");
    reply(&mut app, "path_deleted", json!({ "path": "notes/a.txt" }));
    assert_eq!(app.state_json()["body"], "");
}

#[test]
fn notes_opens_any_text_file_and_saves_it_in_place() {
    let mut app = notes_with_files();
    let commands = reply(&mut app, "open_file", json!({ "path": "docs/plan.txt" }));
    assert_eq!(commands, [read("docs/plan.txt")]);
    reply(&mut app, "file_read", json!({ "path": "docs/plan.txt", "content": "1." }));
    type_text(&mut app, "body", "1. Rest");
    assert_eq!(click(&mut app, "save"), [write("docs/plan.txt", "1. Rest")]);
}

#[test]
fn notes_can_be_patched_with_a_summarize_button() {
    let mut app = notes_with_files();
    type_text(&mut app, "body", "A long story");
    let before: AppState = app.snapshot();
    app.apply_lua_patch(
        r#"
        local old_toolbar, old_update = toolbar, update
        function toolbar(m)
          local row = old_toolbar(m)
          table.insert(row.children, Button { id = "summarize", label = "Summarize", ghost = true })
          return row
        end
        function update(m, msg)
          if msg.type == "summarize" then return m, { cmd.ask("Summarize: " .. m.body) } end
          return old_update(m, msg)
        end
        "#,
    )
    .unwrap();
    let view = app.view();
    let button = view.find("summarize");
    assert!(matches!(button, Some(UiNode::Button { kind: ButtonKind::Ghost, .. })));
    assert!(app.available_messages().contains(&"summarize".to_string()));
    let ask = Command::AskAgent { prompt: "Summarize: A long story".into() };
    assert_eq!(click(&mut app, "summarize"), [ask]);
    type_text(&mut app, "title", "Still works");

    app.restore(&before).unwrap();
    assert!(app.view().find("summarize").is_none());
}

#[test]
fn calculator_calculates() {
    for (keys, expected) in [
        ("7 + 5 =", "12"),
        ("2 + 3 * 4 =", "20"),
        ("1 0 / 4 =", "2.5"),
        (". 1 + . 2 =", "0.3"),
        ("9 - - 1 2 =", "-3"),
        ("1 / 0 =", "Error"),
        ("1 / 0 = 5 + 1 =", "6"),
        ("8 sign * 2 =", "-16"),
        ("1 2 back 5", "15"),
        ("9 9 clear", "0"),
        ("2 0 0 * 5 percent + 1 =", "11"),
        ("0 0 7 . 5 . 5", "7.55"),
    ] {
        let mut app = open("calculator");
        for key in keys.split(' ') {
            let id = match key {
                "=" => "equals:=".to_string(),
                "+" | "-" | "*" | "/" => format!("operator:{key}"),
                "sign" | "back" | "percent" | "clear" => key.to_string(),
                digit => format!("digit:{digit}"),
            };
            assert_eq!(click(&mut app, &id), []);
        }
        assert_eq!(app.state_json()["display"], expected, "{keys}");
    }
}

#[test]
fn todo_keeps_its_list_in_a_file() {
    let mut app = open("todo");
    assert_eq!(reply(&mut app, "files_changed", json!({})), [list(".")]);
    let empty = json!({ "path": ".", "entries": [] });
    assert_eq!(reply(&mut app, "dir_listed", empty), [], "a new list has no file to read");
    let entries = json!({ "path": ".", "entries": [file("todo.txt")] });
    assert_eq!(reply(&mut app, "dir_listed", entries), [read("todo.txt")]);
    let content = "[x] milk\n\n[ ] bread\ncall Ana\n";
    reply(&mut app, "file_read", json!({ "path": "todo.txt", "content": content }));

    let commands = act(&mut app, "toggle:2", Interaction::Toggle(true));
    assert_eq!(commands, [write("todo.txt", "[x] milk\n[x] bread\n[ ] call Ana\n")]);
    assert_eq!(click(&mut app, "clear_done"), [write("todo.txt", "[ ] call Ana\n")]);
    assert_eq!(click(&mut app, "remove:1"), [write("todo.txt", "")]);
}

#[test]
fn todo_adds_tasks_with_enter_the_button_or_an_agent() {
    let mut app = open("todo");
    type_text(&mut app, "draft", "one");
    act(&mut app, "draft", Interaction::Submit("one".into()));
    type_text(&mut app, "draft", " two ");
    click(&mut app, "add");
    assert_eq!(click(&mut app, "add"), [], "an empty task is not added");
    let commands = reply(&mut app, "add", json!({ "value": "three" }));
    assert_eq!(commands, [write("todo.txt", "[ ] one\n[ ] two\n[ ] three\n")]);
    assert_eq!(app.state_json()["draft"], "");
}

#[test]
fn showcase_shows_every_widget_and_reacts() {
    let mut app = open("showcase");
    let mut shown = String::new();
    for tab in 0..5 {
        act(&mut app, "tab", Interaction::Pick(tab));
        shown += &serde_json::to_string(&app.view()).unwrap();
    }
    for widget in
        "window row column flow link split_pane group scroll tabs text icon progress separator \
         bitmap_box button input checkbox slider radio select menu list table"
            .split_whitespace()
    {
        let found = shown.contains(&format!("\"type\":\"{widget}\""));
        assert!(found, "{widget} is missing");
    }

    act(&mut app, "tab", Interaction::Pick(0));
    click(&mut app, "press:primary");
    assert_eq!(app.state_json()["clicks"], 1);
    act(&mut app, "tab", Interaction::Pick(1));
    act(&mut app, "size", Interaction::Pick(2));
    act(&mut app, "volume", Interaction::Slide(75.0));
    assert!(matches!(app.view().find("volume"), Some(UiNode::Slider { value: 75.0, .. })));
    act(&mut app, "sound", Interaction::Toggle(false));
    assert!(matches!(app.view().find("size"), Some(UiNode::Radio { selected_index: 2, .. })));
    act(&mut app, "tab", Interaction::Pick(0));
    click(&mut app, "dialog");
    click(&mut app, "cancel");
    assert_eq!(app.state_json()["clicks"], 1);
    click(&mut app, "dialog");
    assert!(matches!(app.view(), UiNode::Window { modal: true, .. }));
    click(&mut app, "reset");
    assert_eq!(app.state_json()["clicks"], 0);
}
