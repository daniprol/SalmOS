//! Uses Notes the way a person, an agent and the OS would.

use os_core::{Actor, App, AppState, ButtonKind, Command, Interaction, Message, UiNode};
use serde_json::{Value, json};

use super::app::LuaApp;
use super::bundled_tests::{act, click, file, list, open, read, reply, type_text, write};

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

fn show(app: &mut LuaApp, path: &str, content: &str) {
    assert_eq!(reply(app, "file_read", json!({ "path": path, "content": content })), []);
}

fn rename(path: &str, new_path: &str) -> Command {
    Command::RenamePath { path: path.into(), new_path: new_path.into() }
}

/// A timer that belongs to the change number `edit`.
fn timer(delay_ms: u64, msg_type: &str, edit: u64) -> Command {
    Command::Schedule { delay_ms, msg_type: msg_type.into(), payload: json!({ "edit": edit }) }
}

/// The OS says that a file was written.
fn written(app: &mut LuaApp, path: &str) -> Vec<Command> {
    reply(app, "file_written", json!({ "path": path }))
}

fn state(app: &LuaApp, field: &str) -> Value {
    app.state_json()[field].clone()
}

#[test]
fn a_note_saves_itself_after_a_pause() {
    let mut app = notes_with_files();
    assert_eq!(act(&mut app, "pick", Interaction::Pick(1)), [read("notes/b.txt")]);
    show(&mut app, "notes/b.txt", "old");
    assert!(matches!(
        app.view().find("pick"),
        Some(UiNode::List { items, selected_index: Some(1), .. }) if items == &["a", "b"]
    ));
    assert_eq!(type_text(&mut app, "body", "ne"), [timer(1000, "save", 1)]);
    assert_eq!(type_text(&mut app, "body", "new"), [timer(1000, "save", 2)]);
    assert_eq!(reply(&mut app, "save", json!({ "edit": 1 })), [], "more came after it");
    let commands = reply(&mut app, "save", json!({ "edit": 2 }));
    assert_eq!(commands, [write("notes/b.txt", "new")]);
    assert_eq!(state(&app, "changed"), true, "nobody knows yet whether it worked");

    assert_eq!(written(&mut app, "notes/b.txt"), [timer(2000, "hide_saved", 2)]);
    assert_eq!((state(&app, "changed"), state(&app, "status")), (json!(false), json!("Saved")));
    assert_eq!(reply(&mut app, "save", json!({})), [], "there is nothing to save");
    reply(&mut app, "hide_saved", json!({ "edit": 2 }));
    assert_eq!(state(&app, "status"), "");
}

#[test]
fn notes_never_loses_or_overwrites_text() {
    let mut app = notes_with_files();
    type_text(&mut app, "body", "Shopping: milk\nbread");
    let path = "notes/Shopping- milk.txt";
    let save = write(path, "Shopping: milk\nbread");
    assert_eq!(act(&mut app, "pick", Interaction::Pick(0)), [save]);
    let next = written(&mut app, path);
    assert_eq!(next[0], read("notes/a.txt"), "the other note comes only after that");
    show(&mut app, "notes/a.txt", "a");

    assert_eq!(click(&mut app, "new"), []);
    type_text(&mut app, "title", "a");
    assert_eq!(click(&mut app, "new"), [write("notes/a 2.txt", "")]);
    written(&mut app, "notes/a 2.txt");
    assert_eq!(state(&app, "title"), "");
    type_text(&mut app, "body", "  \n");
    assert_eq!(click(&mut app, "new"), [], "an empty note is no note");
}

#[test]
fn another_title_gives_the_file_another_name() {
    let mut app = notes_with_files();
    show(&mut app, "notes/a.txt", "text");
    type_text(&mut app, "title", "b");
    let commands = reply(&mut app, "save", json!({}));
    let renamed = rename("notes/a.txt", "notes/b 2.txt");
    assert_eq!(commands, [write("notes/a.txt", "text"), renamed], "b is another note");
    assert_eq!(written(&mut app, "notes/a.txt"), []);
    let done = json!({ "path": "notes/a.txt", "new_path": "notes/b 2.txt" });
    assert_eq!(reply(&mut app, "path_renamed", done), [timer(2000, "hide_saved", 1)]);
    assert_eq!((state(&app, "title"), state(&app, "path")), (json!("b"), json!("notes/b 2.txt")));

    type_text(&mut app, "body", "more");
    let commands = reply(&mut app, "save", json!({}));
    assert_eq!(commands, [write("notes/b 2.txt", "more")], "its own name is free");
}

#[test]
fn a_note_without_a_title_is_called_like_its_first_line() {
    let mut app = notes_with_files();
    show(&mut app, "docs/plan.txt", "1.\n2.");
    type_text(&mut app, "title", "");
    let commands = reply(&mut app, "save", json!({}));
    assert_eq!(commands[1], rename("docs/plan.txt", "docs/1..txt"));

    let mut app = notes_with_files();
    show(&mut app, "code.lua", "x = 1");
    type_text(&mut app, "title", "");
    assert_eq!(reply(&mut app, "save", json!({})), [write("code.lua", "x = 1")]);
}

#[test]
fn notes_keeps_the_text_when_it_cannot_be_saved() {
    let mut app = notes_with_files();
    type_text(&mut app, "body", "my words");
    let failed = json!({ "cmd": "write_file", "error": "disk full" });
    act(&mut app, "pick", Interaction::Pick(0));
    reply(&mut app, "effect_failed", failed.clone());
    assert_eq!(type_text(&mut app, "body", "my words"), [], "it does not try again by itself");
    for next in ["new", "save"] {
        assert_eq!(click(&mut app, next), [write("notes/my words.txt", "my words")]);
        reply(&mut app, "effect_failed", failed.clone());
        assert_eq!((state(&app, "body"), state(&app, "changed")), (json!("my words"), json!(true)));
        assert_eq!(state(&app, "status"), "Could not save");
    }
    // A refresh, or an answer that comes too late, doesn't replace the text.
    let files = json!({ "path": "notes", "entries": [file("my words.txt")] });
    assert_eq!(reply(&mut app, "dir_listed", files), []);
    show(&mut app, "notes/a.txt", "other");
    assert_eq!(state(&app, "body"), "my words");
}

#[test]
fn the_words_of_an_agent_wait_for_the_person() {
    let mut app = notes_with_files();
    show(&mut app, "notes/a.txt", "text");
    let agent = Actor::Agent("claude".into());
    let words = json!({ "value": "better text" });
    let commands = app.update(Message::new(agent, "w", "body", words));
    assert_eq!(commands, []);
    assert_eq!(state(&app, "status"), "Not saved yet");
    assert_eq!(click(&mut app, "save"), [write("notes/a.txt", "better text")]);
    written(&mut app, "notes/a.txt");
    assert!(app.view().find("save").is_none(), "there is no button without a reason");
}

#[test]
fn write_makes_a_new_note_once_the_names_are_known() {
    let note = json!({ "title": "a", "body": "From the agent" });
    let mut app = open("notes");
    let again = reply(&mut app, "write", note.clone());
    assert!(matches!(&again[..], [Command::Send { window_id: None, msg_type, payload }]
        if msg_type == "write" && *payload == note));

    let mut app = notes_with_files();
    show(&mut app, "notes/b.txt", "text");
    type_text(&mut app, "body", "my words");
    assert_eq!(reply(&mut app, "write", note), [write("notes/b.txt", "my words")]);
    let next = written(&mut app, "notes/b.txt");
    assert_eq!(next[0], write("notes/a 2.txt", "From the agent"));
    written(&mut app, "notes/a 2.txt");
    assert_eq!((state(&app, "title"), state(&app, "changed")), (json!("a"), json!(false)));
    assert_eq!(state(&app, "files"), json!(["a.txt", "b.txt", "a 2.txt"]));
}

#[test]
fn notes_deletes_only_after_the_person_agreed() {
    let mut app = notes_with_files();
    show(&mut app, "notes/a.txt", "text");
    assert_eq!(click(&mut app, "delete"), [Command::DeletePath { path: "notes/a.txt".into() }]);
    assert_eq!(state(&app, "body"), "text");
    reply(&mut app, "path_deleted", json!({ "path": "notes/a.txt" }));
    assert_eq!(state(&app, "body"), "");
}

#[test]
fn notes_opens_any_text_file_and_saves_it_in_place() {
    let mut app = notes_with_files();
    let commands = reply(&mut app, "open_file", json!({ "path": "docs/plan.txt" }));
    assert_eq!(commands, [read("docs/plan.txt")]);
    show(&mut app, "docs/plan.txt", "1.");
    type_text(&mut app, "body", "1. Rest");
    assert_eq!(reply(&mut app, "closing", json!({})), [write("docs/plan.txt", "1. Rest")]);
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
    let ask = Command::AskAgent { prompt: "Summarize: A long story".into(), input: None };
    assert_eq!(click(&mut app, "summarize"), [ask]);
    type_text(&mut app, "title", "Still works");

    app.restore(&before).unwrap();
    assert!(app.view().find("summarize").is_none());
}

#[test]
fn a_window_from_before_opens_again_with_its_text() {
    let mut app = open("notes");
    let old = json!({ "files": ["a.txt"], "path": "notes/a.txt", "title": "a", "body": "my words",
        "changed": true });
    let state = AppState { model: old, ..app.snapshot() };
    app.restore(&state).unwrap();
    assert_eq!(reply(&mut app, "files_changed", json!({})), [list(".")]);
    assert_eq!(reply(&mut app, "save", json!({})), [write("notes/a.txt", "my words")]);
}
