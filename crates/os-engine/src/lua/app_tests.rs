//! Tests of Lua apps as the runtime sees them: loading, updating, patching and undo.

use os_core::language::speak;
use os_core::{
    Actor, App, Capability, Command, IconName, Language, Message, UiNode, message_fields,
};
use serde_json::{Value, json};

use super::app::{LuaApp, load};

const COUNTER: &str = r#"
app = { title = "Counter", icon = "info", capabilities = { "fs_write" }, messages = { "reset" } }

function init() return { count = 0, items = {} } end

function update(m, msg)
  if msg.type == "add" then m.count = m.count + (msg.value or 1) end
  if msg.type == "reset" then return { count = 0, items = {} }, cmd.write_file("log", "reset") end
  if msg.type == "pick" then m.items[#m.items + 1] = msg.index .. msg.actor end
  if msg.type == "crash" then m.count = 99; error("boom") end
  if msg.type == "loop" then while true do end end
end

function view(m)
  if m.count == 13 then error("unlucky") end
  if m.count == 14 then while true do end end
  return Window("Counter", {
    Text(m.count),
    Button { id = "add", label = "Add" },
    Button { id = "remove:1", label = "Remove" },
    Scroll { id = "scroll", Button { id = "remove:2", label = "Remove" } },
  })
end
"#;

fn counter() -> LuaApp {
    load("counter", COUNTER).unwrap()
}

fn send(app: &mut LuaApp, msg_type: &str, payload: Value) -> Vec<Command> {
    app.update(Message::new(Actor::Human, "w", msg_type, payload))
}

fn text(app: &LuaApp) -> String {
    match app.view().children()[0] {
        UiNode::Text { content, .. } => content.clone(),
        other => panic!("expected a text, found {other:?}"),
    }
}

fn error_of(commands: &[Command]) -> &str {
    match commands {
        [Command::ReportError { error }] => error,
        other => panic!("expected an error, found {other:?}"),
    }
}

#[test]
fn an_app_describes_itself() {
    let app = counter();
    assert_eq!((app.id(), app.title()), ("counter", "Counter"));
    assert_eq!(app.info().icon, IconName::Info);
    let odd = "app = { title = 'Odd', icon = 'dragon' } function init() return {} end
        function update(m) return m end function view() return Window('Odd') end";
    assert_eq!(load("odd", odd).unwrap().info().icon, IconName::File);
    assert_eq!(app.capabilities(), [Capability::FsWrite]);
    assert_eq!(app.available_messages(), ["add", "remove", "reset"]);
}

#[test]
fn messages_change_the_model() {
    let mut app = counter();
    assert_eq!(send(&mut app, "add", json!({})), []);
    send(&mut app, "add", json!({ "value": 4 }));
    assert_eq!(text(&app), "5");

    let commands = send(&mut app, "reset", Value::Null);
    assert_eq!(app.state_json(), json!({ "count": 0, "items": [] }));
    assert_eq!(commands, [Command::WriteFile { path: "log".into(), content: "reset".into() }]);
}

#[test]
fn lua_gets_positions_that_count_from_one() {
    let mut app = counter();
    send(&mut app, "pick", json!({ "index": 0 }));
    assert_eq!(app.state_json()["items"], json!(["1human"]));
}

#[test]
fn a_failing_update_changes_nothing_and_reports() {
    let mut app = counter();
    let before = app.state_json();
    let commands = send(&mut app, "crash", json!({}));
    assert_eq!(error_of(&commands), "Lua error: counter.lua:10: boom");
    assert!(error_of(&send(&mut app, "loop", json!({}))).contains("ran too long"));
    assert_eq!(app.state_json(), before);
}

#[test]
fn a_failing_view_shows_its_error() {
    let mut app = counter();
    for (count, expected) in [(13, "unlucky"), (1, "ran too long")] {
        send(&mut app, "add", json!({ "value": count }));
        assert!(text(&app).contains(expected));
    }
}

#[test]
fn broken_apps_do_not_load() {
    let rest = "function update(m) end function view(m) return Window('T', {}) end";
    for (source, expected) in [
        ("x = ".to_string(), "bad.lua:1:"),
        ("while true do end".to_string(), "ran too long"),
        (rest.to_string(), "the app needs a table `app"),
        ("app = {} function update() end".to_string(), "no function `view`"),
        ("app = {} function view() return Window('T', {}) end".to_string(), "no function `update`"),
        (format!("app = {{ capabilities = {{ 'root' }} }} {rest}"), "unknown variant `root`"),
        (format!("app = {{}} function init() return {{ 1 }} end {rest}"), "named fields"),
        ("app = {} function update() end function view() return Row {} end".into(), "a Window"),
    ] {
        let error = load("bad", &source).map(|_| ()).unwrap_err().to_string();
        assert!(error.contains(expected), "{source}\n  got: {error}");
    }
}

#[test]
fn a_patch_can_wrap_the_view_and_the_update() {
    let mut app = counter();
    send(&mut app, "add", json!({}));
    app.apply_lua_patch(
        "local old_view, old_update = view, update
         function view(m)
           local window = old_view(m)
           table.insert(window.children, Button { id = 'double', label = 'Double', ghost = true })
           return window
         end
         function update(m, msg)
           if msg.type == 'double' then m.count = m.count * 2 return m end
           return old_update(m, msg)
         end",
    )
    .unwrap();
    assert!(app.view().find("double").is_some());
    send(&mut app, "double", json!({}));
    send(&mut app, "add", json!({}));
    assert_eq!(text(&app), "3");
}

#[test]
fn a_bad_patch_leaves_everything_as_it_was() {
    let mut app = counter();
    send(&mut app, "add", json!({}));
    let (state, view) = (app.snapshot(), app.view());
    for bad in [
        "function view(",
        "error('no')",
        "while true do end",
        "view = nil",
        "update = 5",
        "function view(m) return Text(m.missing.field) end",
        "function view(m) return Window('T', { { type = 'permission' } }) end",
        "function view(m) while true do end end",
        "count = 5; function init() return 'nothing' end",
    ] {
        assert!(app.apply_lua_patch(bad).is_err(), "{bad}");
        assert_eq!((app.snapshot(), app.view()), (state.clone(), view.clone()), "{bad}");
    }
    send(&mut app, "add", json!({}));
    assert_eq!(text(&app), "2");
}

#[test]
fn a_patch_can_not_add_capabilities() {
    let mut app = counter();
    app.apply_lua_patch("app.capabilities = { 'shell', 'fs_delete' }").unwrap();
    assert_eq!(app.capabilities(), [Capability::FsWrite]);
}

#[test]
fn only_fields_that_are_new_in_init_are_added_to_the_model() {
    let source = "app = {}
        function init() return { draft = 'old', n = 1 } end
        function update(m) m.draft = nil; m.n = 2 end
        function view(m) return Window('T', {}) end";
    let mut app = load("merge", source).unwrap();
    send(&mut app, "x", json!({}));
    app.apply_lua_patch("function init() return { draft = 'old', n = 1, tags = { 'a' } } end")
        .unwrap();
    assert_eq!(app.state_json(), json!({ "n": 2, "tags": ["a"] }));
}

#[test]
fn an_old_window_gets_the_fields_that_its_app_has_now() {
    let source = |init: &str| {
        format!(
            "app = {{}}
             function init() return {{ {init} }} end
             function update(m, msg) if msg.type == 'forget' then m.pick = nil end end
             function view(m) return Window('T', {{ Text(m.pick or 'none') }}) end"
        )
    };
    let mut old = load("a", &source("pick = 1")).unwrap();
    send(&mut old, "forget", json!({}));
    assert_eq!(old.state_json(), json!({}));
    let mut new = load("a", &source("pick = 1, count = 0")).unwrap();
    new.restore(&old.snapshot()).unwrap();
    assert_eq!(new.state_json(), json!({ "count": 0 }), "what was forgotten stays forgotten");
    assert_eq!(text(&new), "none");
}

#[test]
fn snapshots_bring_back_the_model_and_the_patches() {
    let mut app = counter();
    let original = app.snapshot();
    app.apply_lua_patch("function view(m) return Window('T', { Text('patched') }) end").unwrap();
    send(&mut app, "add", json!({}));
    let patched = app.snapshot();

    app.restore(&original).unwrap();
    assert_eq!(text(&app), "0");
    assert_eq!(app.snapshot(), original);

    let mut fresh = counter();
    fresh.restore(&patched).unwrap();
    assert_eq!(text(&fresh), "patched");
    assert_eq!(fresh.snapshot(), patched);
}

#[test]
fn a_failed_restore_changes_nothing() {
    let mut app = counter();
    let before = app.snapshot();
    let mut broken = before.clone();
    broken.model = json!({ "count": 7 });
    broken.patches.push("syntax error".into());
    assert!(app.restore(&broken).is_err());
    assert_eq!(app.snapshot(), before);
}

#[test]
fn a_menu_item_and_selected_rows_reach_the_app() {
    let code = r#"
app = { title = "Rows" }
function init() return { chosen = {}, dropped = 0 } end
function update(m, msg)
  if msg.type == "rows" and msg.dropped then m.dropped = msg.index
  elseif msg.type == "rows" then m.chosen = msg.selected
  elseif msg.type == "clear" then m.chosen = {} end
  return m
end
function view(m)
  return Window("Rows", {
    List { id = "rows", items = { "a", "b", "c" }, selected = m.chosen, drops = { 1 } },
    menus = { { of = "rows", items = { { id = "clear", label = "Clear" } } } },
  })
end"#;
    let mut app = load("rows", code).unwrap();
    assert!(app.available_messages().contains(&"clear".to_string()));
    send(&mut app, "rows", json!({ "index": 2, "selected": [0, 2] }));
    let rows = |app: &LuaApp| match &app.view().children()[0] {
        UiNode::List { selected, .. } => selected.clone(),
        other => panic!("{other:?}"),
    };
    assert_eq!(app.state_json()["chosen"], json!([1, 3]), "Lua counts from 1");
    assert_eq!(rows(&app), Some(vec![0, 2]));
    send(&mut app, "rows", json!({ "index": 0, "dropped": "rows" }));
    assert_eq!(app.state_json()["dropped"], 1);
    send(&mut app, "clear", json!({}));
    assert_eq!(rows(&app), Some(Vec::new()));
}

/// `drawn` is a global, so it shows how often the code of `view` really ran.
const DRAWN: &str = r#"
app = { title = "Drawn", views = { "Other" } }
drawn, seen = 0, 0
function init() return { count = 0 } end
function update(m, msg)
  if msg.type == "add" then m.count = m.count + 1 end
  if msg.type == "look" then seen = seen + 1 end
  if msg.type == "clock" then m.clock = true end
  if msg.type == "at" then m.clock, m.at = false, true end
end
function view(m, name)
  drawn = drawn + 1
  local time = m.clock and os.date("%Y") or m.at and os.date("!%Y", 0) or ""
  return Window("Drawn", { Text((name or "") .. m.count .. tr("Save") .. seen .. time), Text(drawn) })
end
"#;

fn drawn(app: &LuaApp) -> (String, String) {
    let view = app.view();
    match view.children()[..] {
        [UiNode::Text { content, .. }, UiNode::Text { content: drawn, .. }] => {
            (content.clone(), drawn.clone())
        }
        _ => panic!("expected two texts"),
    }
}

#[test]
fn a_view_is_only_made_again_when_something_changed() {
    let mut app = load("drawn", DRAWN).unwrap();
    let first = drawn(&app);
    assert_eq!(first.0, "0Save0");
    assert_eq!(drawn(&app), first);

    let before = app.snapshot();
    send(&mut app, "add", json!({}));
    let added = drawn(&app);
    assert_eq!(added.0, "1Save0");
    assert_eq!(drawn(&app), added);
    // The model is the same as before, but the code knows something new.
    send(&mut app, "look", json!({}));
    assert_eq!(drawn(&app).0, "1Save1");

    app.restore(&before).unwrap();
    assert_eq!(drawn(&app).0, "0Save1");
    app.view_as("Other").unwrap();
    assert_eq!(drawn(&app).0, "Other0Save1");
    app.apply_lua_patch("local old = view function view(m, n) m.count = 7 return old(m, n) end")
        .unwrap();
    assert_eq!(drawn(&app).0, "Other7Save0");
}

#[test]
fn a_kept_view_is_in_the_language_of_the_person() {
    let app = load("drawn", DRAWN).unwrap();
    assert_eq!(drawn(&app).0, "0Save0");
    speak(Language::Spanish);
    assert_eq!(drawn(&app).0, "0Guardar0");
    speak(Language::English);
    assert_eq!(drawn(&app).0, "0Save0");
}

#[test]
fn a_view_with_the_time_is_never_kept() {
    let mut app = load("drawn", DRAWN).unwrap();
    send(&mut app, "clock", json!({}));
    assert_ne!(drawn(&app).1, drawn(&app).1);
    // A certain day is always the same.
    send(&mut app, "at", json!({}));
    assert_eq!(drawn(&app).0, "0Save01970");
    assert_eq!(drawn(&app).1, drawn(&app).1);
}

#[test]
fn an_app_says_what_belongs_into_its_messages() {
    let with = |fields: &str| {
        let source =
            COUNTER.replace("messages = { \"reset\" }", &format!("fields = {{ {fields} }}"));
        load("counter", &source)
    };
    let app = with("add = { value = 'how much' }, reset = {}").unwrap();
    let expected = message_fields(&[("add", &[("value", "how much")]), ("reset", &[])]);
    assert_eq!(app.message_fields(), expected);
    assert!(with("").unwrap().message_fields().is_empty());
    assert!(counter().message_fields().is_empty());
    let error = with("add = 'how much'").map(drop).unwrap_err().to_string();
    assert!(error.contains("the `app` table: `fields`"), "{error}");
}

#[test]
fn an_app_says_what_its_parts_show() {
    let with = |parts: &str| {
        let parts = format!("messages = {{ \"reset\" }}, parts = {{ {parts} }}");
        load("counter", &COUNTER.replace("messages = { \"reset\" }", &parts))
    };
    let app = with("total = 'nothing'").unwrap();
    assert_eq!(app.info().parts, app.parts());
    assert_eq!(app.parts()["total"], "nothing");
    assert!(with("").unwrap().parts().is_empty());
    let long = format!("total = '{}'", "x".repeat(81));
    for (parts, why) in [("'total'", "`parts` says what each"), (long.as_str(), "at most 80")] {
        let error = with(parts).map(drop).unwrap_err().to_string();
        assert!(error.contains(why), "{error}");
    }
}
