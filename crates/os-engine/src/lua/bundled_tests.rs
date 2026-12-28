//! Uses the apps in `apps/` the way a person would. Notes has its own file, `notes_tests.rs`.

use std::path::Path;

use os_core::{Actor, App, Command, Interaction, Message, UiNode};
use serde_json::{Value, json};

use super::app::{LuaApp, load};
use super::find_apps;

fn folder() -> &'static Path {
    Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../apps"))
}

pub(super) fn open(id: &str) -> LuaApp {
    let source = std::fs::read_to_string(folder().join(format!("{id}.lua"))).unwrap();
    load(id, &source).unwrap()
}

/// Uses a widget, which must be in the window.
#[track_caller]
pub(super) fn act(app: &mut LuaApp, widget: &str, interaction: Interaction) -> Vec<Command> {
    assert!(app.view().find(widget).is_some(), "there is no widget `{widget}`");
    let commands = app.update(interaction.into_message(Actor::Human, "w", widget));
    assert_healthy(app, &commands);
    commands
}

#[track_caller]
pub(super) fn click(app: &mut LuaApp, widget: &str) -> Vec<Command> {
    act(app, widget, Interaction::Click)
}

#[track_caller]
pub(super) fn type_text(app: &mut LuaApp, widget: &str, text: &str) -> Vec<Command> {
    act(app, widget, Interaction::Type(text.into()))
}

/// Answers a command, or tells the app that something happened.
#[track_caller]
pub(super) fn reply(app: &mut LuaApp, msg_type: &str, payload: Value) -> Vec<Command> {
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

pub(super) fn list(path: &str) -> Command {
    Command::ListDir { path: path.into() }
}

pub(super) fn read(path: &str) -> Command {
    Command::ReadFile { path: path.into(), lines: None }
}

pub(super) fn write(path: &str, content: &str) -> Command {
    Command::WriteFile { path: path.into(), content: content.into() }
}

pub(super) fn file(name: &str) -> Value {
    json!({ "name": name, "is_dir": false, "size": 1 })
}

#[test]
fn all_bundled_apps_load() {
    let (apps, problems) = find_apps(folder());
    assert_eq!(problems, []);
    let ids: Vec<_> = apps.iter().map(|(info, _)| info.id.as_str()).collect();
    assert_eq!(ids, ["calculator", "code", "notes", "poll", "sheets", "showcase", "todo", "write"]);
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
fn the_calculator_shows_which_operator_waits() {
    let mut app = open("calculator");
    let is_down = |app: &LuaApp| {
        matches!(app.view().find("operator:*"), Some(UiNode::Button { active: true, .. }))
    };
    click(&mut app, "digit:7");
    click(&mut app, "operator:*");
    assert!(is_down(&app));
    click(&mut app, "digit:2");
    assert!(!is_down(&app));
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
fn todo_adds_tasks_with_enter_or_from_an_agent() {
    let mut app = open("todo");
    assert_eq!(type_text(&mut app, "draft", "one"), []);
    act(&mut app, "draft", Interaction::Submit("one".into()));
    act(&mut app, "draft", Interaction::Submit(" two ".into()));
    let nothing = act(&mut app, "draft", Interaction::Submit(" ".into()));
    assert_eq!(nothing, [], "an empty task is not added");
    let commands = reply(&mut app, "add", json!({ "value": "three" }));
    assert_eq!(commands, [write("todo.txt", "[ ] one\n[ ] two\n[ ] three\n")]);
    assert_eq!(app.state_json()["draft"], "");
}

#[test]
fn showcase_shows_every_widget_and_reacts() {
    let mut app = open("showcase");
    let mut shown = String::new();
    for tab in 0..10 {
        act(&mut app, "tab", Interaction::Pick(tab));
        shown += &serde_json::to_string(&app.view()).unwrap();
    }
    for widget in
        "window row column flow link split_pane group scroll tabs grid text icon progress chart diff \
         separator bitmap_box preview button input terminal checkbox slider radio select menu \
         list table steps"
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

#[test]
fn write_changes_the_table_of_the_person() {
    let mut app = open("write");
    reply(&mut app, "open_file", json!({ "path": "trip.docx" }));
    let about = |cells: Option<&str>| {
        let style = json!({ "kind": "plain", "looks": [], "align": "start" });
        json!({ "path": "trip.docx", "lines": 5, "version": 1, "saved": true, "style": style, "cells": cells })
    };
    reply(&mut app, "document", about(Some("B2:C3")));
    let mut chosen = |index: usize| {
        let commands = act(&mut app, "in_table", Interaction::Pick(index));
        let [Command::EditDocument { table, .. }] = commands.as_slice() else {
            panic!("{commands:?}")
        };
        serde_json::to_value(&table[0]).unwrap()
    };
    let wanted = [("insert", "2:3"), ("insert", "4:5"), ("insert", "B:C"), ("insert", "D:E")];
    for (index, (change, at)) in wanted.into_iter().enumerate() {
        assert_eq!(chosen(index), json!({ "change": change, "at": at }));
    }
    assert_eq!(chosen(4), json!({ "change": "remove", "at": "2:3" }));
    assert_eq!(chosen(5), json!({ "change": "remove", "at": "B:C" }));
    reply(&mut app, "document", about(None));
    assert!(app.view().find("in_table").is_none() && app.view().find("table").is_some());
}

#[test]
fn write_puts_a_picture_of_the_workspace_into_a_word_file() {
    let mut app = open("write");
    reply(&mut app, "open_file", json!({ "path": "trip.docx" }));
    let style = json!({ "kind": "plain", "looks": [], "align": "start" });
    let about =
        json!({ "path": "trip.docx", "lines": 5, "version": 1, "saved": true, "style": style });
    reply(&mut app, "document", about);
    assert!(!click(&mut app, "picture").is_empty());
    let hit = |path: &str| json!({ "path": path, "is_dir": false });
    let found = json!([hit("photos/Lake.PNG"), hit("png.txt")]);
    reply(&mut app, "files_found", json!({ "path": ".", "words": ".png", "found": found }));
    let found = json!([hit("beach.jpg")]);
    reply(&mut app, "files_found", json!({ "path": ".", "words": ".jpg", "found": found }));
    let commands = act(&mut app, "pick_picture", Interaction::Pick(1));
    let (path, picture) = ("trip.docx".into(), "photos/Lake.PNG".into());
    assert_eq!(commands, [Command::InsertPicture { path, picture }]);
    assert!(app.view().find("pick_picture").is_none());
}
