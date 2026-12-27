//! Workspaces: what is on the screen in one, which files it has, and what others get of it.

use os_core::{Role, Scope, Source};

use super::*;
use crate::runtime::test_app::SharedStore;
use crate::wasm::tests::{counter, in_package};

const TRIP: &str = "space:Trip";

/// Tries what it is told, and keeps what came of it.
const SPY: &str = r#"
app = { title = "Spy", capabilities = { "fs_read", "shell" } }
function init() return { last = "", path = "" } end
function update(m, msg)
  if msg.type == "read" then return m, cmd.read_file(msg.value) end
  if msg.type == "run" then return m, cmd.shell(msg.value) end
  m.last, m.path = msg.type, msg.path or ""
  return m
end
function view(m) return Window("Spy", { Input("read", ""), Input("run", "") }) end
"#;

/// A desk with a note of the person, in a new workspace.
fn trip() -> Desk {
    let mut desk = desk(&[("notes/diary.txt", "secret")]);
    desk.open("notes");
    make_trip(&mut desk);
    desk
}

fn make_trip(desk: &mut Desk) {
    desk.os("os.new_space", json!({ "name": "Trip" }));
}

fn on_screen(desk: &mut Desk) -> Vec<String> {
    let windows = desk.os.desktop().windows;
    let mut ids: Vec<_> = windows.iter().filter_map(|it| it.id().map(String::from)).collect();
    ids.sort();
    ids
}

fn say(desk: &mut Desk, actor: Actor, window: &str, msg_type: &str, payload: Value) {
    desk.os.dispatch(Message::new(actor, window, msg_type, payload)).unwrap();
}

fn marta() -> Actor {
    Actor::Remote("Marta".into())
}

#[test]
fn a_workspace_has_windows_of_its_own_and_settings_are_everywhere() {
    let mut desk = trip();
    assert_eq!(on_screen(&mut desk), ["talk"]);
    desk.open("notes");
    desk.open("settings");
    assert_eq!(on_screen(&mut desk), ["notes-2", "settings", "talk"]);

    desk.act(BAR_ID, "space", Interaction::Pick(0));
    assert_eq!(on_screen(&mut desk), ["notes", "settings"]);
    desk.act(BAR_ID, "space", Interaction::Pick(1));
    assert_eq!(on_screen(&mut desk), ["notes-2", "settings", "talk"]);
    desk.act(BAR_ID, "space", Interaction::Pick(2));
    assert!(desk.text("people").contains("New workspace"), "the last choice makes a new one");
}

#[test]
fn an_app_in_a_workspace_sees_only_its_folder() {
    let mut desk = trip();
    desk.open("notes");
    assert_eq!(desk.model("notes-2")["files"], json!([]));
    desk.write("notes-2", "body", "Tickets");
    desk.pause(1000);
    assert_eq!(desk.file("Workspaces/Trip/notes/Tickets.txt").unwrap(), "Tickets");
    desk.open("files");
    let files = desk.text("files");
    assert!(files.contains("notes") && !files.contains("Workspaces"), "{files}");

    desk.os.open_app_from_source(Actor::Human, "spy", SPY).unwrap();
    for path in ["notes/diary.txt", "../../notes/diary.txt", "/etc/hostname"] {
        desk.write("spy", "read", path);
        assert_eq!(desk.model("spy")["last"], "effect_failed", "{path}");
    }
    desk.write("spy", "read", "notes/Tickets.txt");
    assert_eq!(desk.model("spy")["last"], "file_read");
    assert_eq!(desk.model("spy")["path"], "notes/Tickets.txt");
    desk.write("spy", "run", "ls");
    assert_eq!(desk.model("spy")["last"], "effect_failed", "a command would see everything");
}

#[test]
fn the_folders_of_an_app_are_those_of_its_workspace() {
    let mut desk = trip();
    desk.open("notes");
    desk.write("notes-2", "body", "Tickets");
    desk.pause(1000);
    let limited = SPY.replace("{ title =", r#"{ folders = { "notes" }, title ="#);
    desk.os.open_app_from_source(Actor::Human, "spy", &limited).unwrap();
    desk.write("spy", "read", "notes/Tickets.txt");
    assert_eq!(desk.model("spy")["last"], "file_read");
    desk.write("spy", "read", "todo.txt");
    assert_eq!(desk.model("spy")["last"], "effect_failed");
    assert!(desk.text("spy").contains("own folders"));
}

#[test]
fn undo_opens_a_window_where_it_was() {
    let mut desk = trip();
    desk.open("notes");
    desk.act(BAR_ID, "space", Interaction::Pick(1));
    say(&mut desk, Actor::Human, "notes-2", "os.close", json!({}));
    desk.act(BAR_ID, "space", Interaction::Pick(0));
    desk.os("os.undo", json!({}));
    assert_eq!(on_screen(&mut desk), ["notes"]);
    desk.act(BAR_ID, "space", Interaction::Pick(1));
    assert_eq!(on_screen(&mut desk), ["notes-2", "talk"]);
}

#[test]
fn workspaces_and_their_talk_are_there_after_a_restart() {
    let store = SharedStore::default();
    let mut desk = desk_from(&[], |config| config.store = Box::new(store.clone()));
    make_trip(&mut desk);
    say(&mut desk, Actor::Human, "talk", "draft", json!({ "value": "Hello", "submit": true }));
    drop(desk);
    let mut again = desk_from(&[], |config| config.store = Box::new(store.clone()));
    assert_eq!(on_screen(&mut again), ["talk"]);
    assert!(again.text("talk").contains("Hello"));
}

#[test]
fn guests_get_the_windows_of_the_workspace_and_write_in_its_talk() {
    let mut desk = trip();
    let invite = desk.os.share(Scope::Space { id: TRIP.into() }, Role::Editor);
    desk.os.set_link(&invite, "quic://trip".into());
    say(&mut desk, Actor::Human, "talk", "draft", json!({ "value": "For Ma" }));
    // The person looks at something else meanwhile.
    desk.act(BAR_ID, "space", Interaction::Pick(0));
    let scope = Scope::Space { id: TRIP.into() };
    let theirs = desk.os.desktop_for(&scope);
    let ids: Vec<_> = theirs.windows.iter().filter_map(UiNode::id).collect();
    assert_eq!(ids, ["talk"]);
    assert!(!format!("{theirs:?}").contains("For Ma"), "what the host types is not theirs");

    say(&mut desk, marta(), "talk", "draft", json!({ "value": "Hi!", "submit": true }));
    let talk = desk.model("talk");
    assert_eq!(
        (&talk["lines"][0]["who"], &talk["lines"][0]["text"]),
        (&json!("Marta"), &json!("Hi!"))
    );
    assert_eq!(talk["draft"], "For Ma", "a guest doesn't clear what the host types");
    let news = |desk: &mut Desk| {
        desk.os.desktop();
        let Some(UiNode::Select { options, .. }) = desk.window(BAR_ID).find("space").cloned()
        else {
            panic!("there is no choice of workspaces")
        };
        options[1].clone()
    };
    assert_eq!(news(&mut desk), "Trip (1)");
    desk.act(BAR_ID, "space", Interaction::Pick(1));
    assert_eq!(news(&mut desk), "Trip");

    for (msg_type, payload) in [
        ("os.new_space", json!({ "name": "Theirs" })),
        ("os.go_space", json!({})),
        ("os.remove_space", json!({ "id": TRIP })),
    ] {
        let message = Message::new(marta(), "desktop", msg_type, payload);
        assert!(desk.os.dispatch(message).is_err(), "{msg_type} is only for the person here");
    }
}

#[test]
fn a_removed_workspace_ends_its_links_and_keeps_its_files() {
    let mut desk = trip();
    desk.open("notes");
    desk.write("notes-2", "body", "Tickets");
    desk.pause(1000);
    desk.os.share(Scope::Space { id: TRIP.into() }, Role::Viewer);
    desk.open("people");
    desk.act("people", "who", Interaction::Pick(2));
    desk.click("people", &format!("space_remove:{TRIP}"));
    assert_eq!(on_screen(&mut desk), ["notes", "people"]);
    assert!(desk.os.invites().is_empty());
    assert_eq!(desk.file("Workspaces/Trip/notes/Tickets.txt").unwrap(), "Tickets");
}

#[test]
fn a_name_must_also_work_for_a_folder() {
    let mut desk = trip();
    for name in ["", " ", "a/b", "..", "c:d", "trip", &"x".repeat(41)] {
        let message =
            Message::new(Actor::Human, "desktop", "os.new_space", json!({ "name": name }));
        assert!(desk.os.dispatch(message).is_err(), "`{name}` is taken as a name");
    }
}

/// Puts an app into the talk with its menu, as `actor`.
fn put(desk: &mut Desk, actor: Actor, title: &str) {
    let index = desk.items("talk", "put").iter().position(|app| app == title).unwrap();
    say(desk, actor, "talk", "put", json!({ "index": index }));
}

#[test]
fn everybody_votes_in_the_card_of_a_poll() {
    let mut desk = trip();
    assert_eq!(desk.items("talk", "put"), ["Poll", "To-do"]);
    put(&mut desk, marta(), "Poll");
    assert_eq!(on_screen(&mut desk), ["talk"], "its window begins minimized");
    let line = desk.model("talk")["lines"][0].clone();
    assert_eq!(
        (&line["who"], &line["text"], &line["card"]),
        (&json!("Marta"), &json!("Poll"), &json!("poll"))
    );

    desk.write("talk", "card:poll:question", "Where do we eat?");
    let answer = json!({ "arg": "poll:answer", "value": "Taberna", "submit": true });
    say(&mut desk, marta(), "talk", "card", answer);
    desk.click("talk", "card:poll:vote:1");
    say(&mut desk, marta(), "talk", "card", json!({ "arg": "poll:vote:1" }));
    let poll = desk.model("poll");
    assert_eq!(poll["question"], "Where do we eat?");
    assert_eq!(poll["answers"], json!([{ "text": "Taberna", "votes": ["human", "remote:Marta"] }]));
    desk.os("os.undo", json!({}));
    assert_eq!(
        desk.model("poll")["answers"][0]["votes"],
        json!(["human"]),
        "undo works as everywhere"
    );

    desk.click("talk", "open_card:poll");
    assert_eq!(on_screen(&mut desk), ["poll", "talk"]);
    say(&mut desk, Actor::Human, "poll", "os.close", json!({}));
    assert!(desk.text("talk").contains("Its window is closed."));
}

#[test]
fn a_card_reaches_only_the_windows_of_its_workspace() {
    let mut desk = trip();
    for id in ["notes:body", "talk:say", "poll:vote:1"] {
        say(&mut desk, marta(), "talk", "card", json!({ "arg": id, "value": "x" }));
    }
    assert_eq!(desk.model("notes")["body"], "");
    say(&mut desk, marta(), "talk", "show_card", json!({ "window": "notes" }));
    say(&mut desk, marta(), "talk", "card", json!({ "arg": "notes:body", "value": "x" }));
    assert_eq!(desk.model("notes")["body"], "", "it is on the person's own desktop");
    put(&mut desk, Actor::Human, "To-do");
    let close = json!({ "arg": "todo:os.close" });
    say(&mut desk, marta(), "talk", "card", close);
    assert!(desk.os.app("todo").is_some());
    let message = Message::new(marta(), "talk", "os.put_card", json!({ "app": "calculator" }));
    assert!(desk.os.dispatch(message).is_err(), "it has no card");
}

/// Opens a file of the SalmOS folder in the drawer, and looks at what is in it.
fn look_at(desk: &mut Desk, path: &str) -> String {
    let look = json!({ "msg_type": "look_at_file", "payload": { "path": path } });
    desk.os("os.open", json!({ "app": "drawer", "message": look }));
    desk.text("drawer")
}

#[test]
fn a_workspace_goes_to_somebody_else_as_one_file() {
    let mut desk = trip();
    desk.open("notes");
    desk.write("notes-2", "body", "Tickets");
    desk.pause(1000);
    desk.os.open_app_from_source(Actor::Human, "spy", SPY).unwrap();
    put(&mut desk, marta(), "Poll");
    desk.write("talk", "card:poll:question", "Where do we eat?");
    desk.open("people");
    desk.act("people", "who", Interaction::Pick(2));
    desk.act("people", "space_talk", Interaction::Toggle(true));
    desk.click("people", &format!("space_save:{TRIP}"));
    let file = desk.file("Trip.salmos").unwrap();
    assert!(!file.contains("secret"), "nothing from outside of the workspace");

    let mut other = desk_from(&[("Trip.salmos", &file)], |_| {});
    other.open("notes");
    make_trip(&mut other);
    let page = look_at(&mut other, "Trip.salmos");
    for words in ["Spy", "Poll", "What its apps may do", "files: 1"] {
        assert!(page.contains(words), "{words} in {page}");
    }
    other.click("drawer", "get");
    let info = other.os.system_info();
    assert_eq!(info.space.as_deref(), Some("space:Trip 2"), "there was one with this name");
    assert_eq!(on_screen(&mut other), ["drawer", "notes-2", "spy", "talk-2"]);
    assert_eq!(other.file("Workspaces/Trip 2/notes/Tickets.txt").unwrap(), "Tickets");
    assert_eq!(other.model("notes-2")["body"], "Tickets");
    let from = Source::File { path: "Trip.salmos".into() };
    assert_eq!(other.os.foreign_in("spy"), [from], "an agent must know that");

    // The card is still connected with its window.
    assert_eq!(other.model("talk-2")["space"], "space:Trip 2");
    other.write("talk-2", "card:poll:question", "Lunch?");
    assert_eq!(other.model("poll")["question"], "Lunch?");
    assert_eq!(other.file("notes/Tickets.txt"), None);
}

#[test]
fn a_file_with_a_workspace_brings_no_window_about_the_whole_computer() {
    let window = |id: &str| {
        json!({ "id": id, "app_id": id, "title": id, "source": null, "error": null,
            "rect": { "x": 0, "y": 0, "w": 300, "h": 300 }, "minimized": false,
            "state": { "model": {}, "patches": [] } })
    };
    let windows = ["terminal", "settings", "calculator", "../x"].map(window);
    let file = json!({ "id": "workspace", "name": "../Trip", "version": "1", "kind": "space",
        "data": { "windows": windows }, "files": { "files/.env": "KEY=1", "other/x": "y" } });
    let mut desk = desk(&[("got.salmos", &file.to_string())]);
    look_at(&mut desk, "got.salmos");
    desk.click("drawer", "get");
    assert_eq!(desk.os.system_info().spaces[0].name, "Trip");
    assert_eq!(on_screen(&mut desk), ["calculator", "drawer", "talk"]);
    let message = Message::new(marta(), "desktop", "os.open_space", json!({ "package": file }));
    assert!(desk.os.dispatch(message).is_err());
}

#[test]
fn a_compiled_app_goes_with_its_workspace() {
    let program = counter(json!(["fs_write"]), json!([]));
    let mut desk = desk(&[("count.salmos", &in_package(&program))]);
    look_at(&mut desk, "count.salmos");
    desk.click("drawer", "get");
    make_trip(&mut desk);
    desk.open("count");
    desk.click("count", "add:1");
    desk.os.act(Message::new(marta(), "count", "os.share", json!({ "arg": "editor" })));
    assert!(desk.text("count").contains("can't send"));
    desk.os("os.save_space", json!({ "id": TRIP }));
    let file = desk.file("Trip.salmos").unwrap();
    assert!(!file.contains("can't send"), "old problems stay here");

    let mut other = desk_from(&[("Trip.salmos", &file)], |_| {});
    let page = look_at(&mut other, "Trip.salmos");
    assert!(page.contains("What its apps may do") && page.contains("files: 0"), "{page}");
    other.click("drawer", "get");
    assert_eq!(other.model("count")["count"], 1);
    assert!(other.text("count").contains("Add"));
}
