//! Apps in WebAssembly from the outside. The programs are written by hand, in the text form of
//! WebAssembly, so that the tests need no other compiler.

use os_core::{Actor, App, AppState, Capability, Command, May, Message, Package, UiNode};
use serde_json::{Value, json};

use super::packages::{packed, program_in};
use super::{Program, Programs, look};
use crate::harness::agent;
use crate::lua::find_apps;
use crate::lua::pin::pin;
use crate::runtime::test_app::TestDesk;

/// A program that knows its three answers by heart. It finds out which one is wanted from the letter
/// after `{"ask":{"call":"`: `start`, `update` or `view`.
fn program(start: &Value, update: &Value, view: &Value) -> Vec<u8> {
    let [start, update, view] = [start, update, view].map(Value::to_string);
    let text = |answer: &str| answer.replace('\\', "\\\\").replace('"', "\\\"");
    let ends = [start.len(), update.len(), view.len()];
    let code = format!(
        r#"(module
          (import "wasi_snapshot_preview1" "fd_read"
            (func $read (param i32 i32 i32 i32) (result i32)))
          (import "wasi_snapshot_preview1" "fd_write"
            (func $write (param i32 i32 i32 i32) (result i32)))
          (memory (export "memory") 2)
          (data (i32.const 1000) "{}")
          (data (i32.const 20000) "{}")
          (data (i32.const 40000) "{}")
          (func $say (param $at i32) (param $length i32)
            (i32.store (i32.const 0) (local.get $at))
            (i32.store (i32.const 4) (local.get $length))
            (drop (call $write (i32.const 1) (i32.const 0) (i32.const 1) (i32.const 8))))
          (func (export "_start") (local $letter i32)
            (i32.store (i32.const 0) (i32.const 100))
            (i32.store (i32.const 4) (i32.const 18))
            (drop (call $read (i32.const 0) (i32.const 0) (i32.const 1) (i32.const 8)))
            (local.set $letter (i32.load8_u (i32.const 116)))
            (if (i32.eq (local.get $letter) (i32.const 115))
              (then (call $say (i32.const 1000) (i32.const {}))))
            (if (i32.eq (local.get $letter) (i32.const 117))
              (then (call $say (i32.const 20000) (i32.const {}))))
            (if (i32.eq (local.get $letter) (i32.const 118))
              (then (call $say (i32.const 40000) (i32.const {}))))))"#,
        text(&start),
        text(&update),
        text(&view),
        ends[0],
        ends[1],
        ends[2]
    );
    wat::parse_str(code).unwrap()
}

/// A program that does this and nothing else.
fn does(body: &str) -> Vec<u8> {
    let code = format!(
        r#"(module
          (import "wasi_snapshot_preview1" "fd_write"
            (func $write (param i32 i32 i32 i32) (result i32)))
          (import "wasi_snapshot_preview1" "path_open"
            (func $open (param i32 i32 i32 i32 i32 i64 i64 i32 i32) (result i32)))
          (import "wasi_snapshot_preview1" "proc_exit" (func $exit (param i32)))
          (memory (export "memory") 1)
          (data (i32.const 100) "no idea")
          (func $deeper (call $deeper) (call $deeper))
          (func (export "_start") {body}))"#
    );
    wat::parse_str(code).unwrap()
}

fn window(children: Value) -> Value {
    json!({ "type": "window", "title": "Counter", "children": children })
}

/// An app that counts to one, and asks for these commands when it does.
pub(crate) fn counter(may: Value, commands: Value) -> Vec<u8> {
    let start = json!({ "title": "Counter", "icon": "clock", "may": may, "remember": ["count"],
        "messages": ["reset"], "model": { "count": 0, "step": 1 } });
    let update = json!({ "model": { "count": 1, "step": 1 }, "commands": commands });
    let button = json!({ "type": "button", "id": "add:1", "label": "Add" });
    program(&start, &update, &window(json!([button])))
}

/// The text of a package with this program, which may only write files.
pub(crate) fn in_package(program: &[u8]) -> String {
    let package = json!({ "id": "count", "name": "Counter", "version": "1.0", "entry": "my.wasm",
        "may": ["fs_write"], "files": { "my.wasm": packed(program) } });
    package.to_string()
}

fn message(msg_type: &str) -> Message {
    Message::new(Actor::Human, "counter", msg_type, json!({}))
}

fn problem(bytes: &[u8]) -> String {
    look("x", bytes).map(drop).unwrap_err().to_string()
}

#[test]
fn a_program_is_an_app_like_every_other() {
    let read = json!([{ "cmd": "read_file", "path": "a.txt" }]);
    let mut app = look("counter", &counter(json!(["fs_read"]), read)).unwrap();
    assert_eq!((app.id(), app.title()), ("counter", "Counter"));
    assert_eq!(app.capabilities(), [Capability::FsRead]);
    assert_eq!(app.state_json()["count"], 0);
    assert_eq!(app.available_messages(), ["add", "reset"]);
    assert_eq!(app.remembers(), ["count"]);

    let commands = app.update(message("add"));
    assert_eq!(commands, [Command::ReadFile { path: "a.txt".into(), lines: None }]);
    assert_eq!(app.state_json()["count"], 1);
    assert!(app.apply_lua_patch("x = 1").unwrap_err().to_string().contains("compiled program"));
}

#[test]
fn an_older_model_gets_the_new_fields() {
    let mut app = look("counter", &counter(json!([]), json!([]))).unwrap();
    app.restore(&AppState { model: json!({ "count": 7 }), patches: Vec::new() }).unwrap();
    assert_eq!(app.snapshot().model, json!({ "count": 7, "step": 1 }));
}

#[test]
fn a_program_that_goes_wrong_is_stopped_and_explained() {
    for (body, expected) in [
        ("(loop (br 0))", "took too long"),
        ("(drop (memory.grow (i32.const 2000)))", "more than 64 MB"),
        ("(call $deeper)", "stack"),
        ("(unreachable)", "unreachable"),
        ("(call $exit (i32.const 3))", "3"),
        // Its words are at 100, and a list of places to write from is at 0.
        (
            "(i32.store (i32.const 0) (i32.const 100)) (i32.store (i32.const 4) (i32.const 7))
             (drop (call $write (i32.const 2) (i32.const 0) (i32.const 1) (i32.const 8)))
             (call $exit (i32.const 1))",
            "no idea",
        ),
        (
            "(i32.store (i32.const 0) (i32.const -1)) (i32.store (i32.const 4) (i32.const 7))
             (drop (call $write (i32.const 1) (i32.const 0) (i32.const 1) (i32.const 8)))",
            "outside of its memory",
        ),
        ("(nop)", "its answer"),
    ] {
        let problem = problem(&does(body));
        assert!(problem.contains(expected), "{body}: {problem}");
    }
}

#[test]
fn a_program_reaches_nothing_outside() {
    // 8 means that there is no such file.
    let open = "(if (i32.ne (i32.const 8) (call $open (i32.const 3) (i32.const 0) (i32.const 0)
        (i32.const 0) (i32.const 0) (i64.const 0) (i64.const 0) (i32.const 0) (i32.const 0)))
        (then (unreachable)))";
    assert_eq!(Program::new(&does(open)).unwrap().run(Vec::new()).unwrap(), b"");
    let foreign = r#"(module (import "env" "socket" (func)) (func (export "_start")))"#;
    assert!(problem(&wat::parse_str(foreign).unwrap()).contains("`env.socket`"));
    let library = wat::parse_str("(module)").unwrap();
    assert!(problem(&library).contains("`_start`"));
    assert!(problem(b"app = {}").contains("the program of this app"));
}

#[test]
fn only_the_os_has_some_widgets_commands_and_rights() {
    let start = |may: Value| json!({ "title": "x", "may": may, "model": {} });
    let update = json!({ "model": {}, "commands": [{ "cmd": "empty_bin", "items": ["a"] }] });
    let question = json!([{ "type": "permission", "id": "1", "actor": "a", "action": "b",
        "detail": "" }]);
    let fake = program(&start(json!([])), &update, &window(question));
    assert!(problem(&fake).contains("only the OS"));
    let mail = program(&start(json!(["mail"])), &update, &window(json!([])));
    assert!(problem(&mail).contains("only the app Mail"));
    let list = program(&start(json!([])), &update, &json!({ "type": "separator" }));
    assert!(problem(&list).contains("must be a window"));

    let mut app = look("x", &program(&start(json!([])), &update, &window(json!([])))).unwrap();
    let refused = app.update(message("go"));
    assert!(
        matches!(&refused[..], [Command::ReportError { error }] if error.contains("empty_bin"))
    );
}

#[test]
fn the_line_of_a_program_names_exactly_what_was_kept() {
    let folder = tempfile::tempdir().unwrap();
    let programs = Programs::open(folder.path());
    let bytes = counter(json!(["fs_read", "shell"]), json!([]));
    let code = programs.keep(&bytes).unwrap();
    assert_eq!(programs.keep(&bytes).unwrap(), code);
    assert!(programs.keep(b"not a program").is_err());
    assert_eq!(programs.read(&pin(&code, &May::default())).unwrap().unwrap(), bytes);
    assert!(programs.read("app = {}").is_none());
    assert!(programs.read("-- wasm: ../../secret").unwrap().is_err());

    let make = programs.clone().or(|_, _| Err(os_core::OsError::Invalid("Lua".into())));
    let limited = make("counter", &pin(&code, &May::from_words(["fs_read"]))).unwrap();
    assert_eq!(limited.capabilities(), [Capability::FsRead]);
    assert!(make("x", "app = {}").map(drop).unwrap_err().to_string().ends_with("Lua"));

    let file = std::fs::read_dir(folder.path().join("programs")).unwrap().next().unwrap().unwrap();
    std::fs::write(file.path(), counter(json!([]), json!([]))).unwrap();
    let changed = make("counter", &code).map(drop).unwrap_err().to_string();
    assert!(changed.contains("not what it was"), "{changed}");
}

#[test]
fn a_program_in_the_drawer_opens_runs_and_can_be_undone() {
    let mut desk = TestDesk::new();
    let program = counter(json!(["fs_write", "shell"]), json!([]));
    let package = |text: &str| {
        let source = json!({ "from": "file", "path": "got/count.salmos" });
        json!({ "package": Package::read(text).unwrap(), "source": source })
    };
    desk.person("desktop", "os.import_app", package(&in_package(&program)));
    let saved = desk.os.system_info().saved_apps.remove(0);
    assert_eq!((saved.info.id.as_str(), saved.info.title.as_str()), ("count", "Counter"));
    assert_eq!(saved.may.capabilities, [Capability::FsWrite]);

    desk.open("count");
    desk.person("count", "add", json!({}));
    assert_eq!(desk.model("count")["count"], 1);
    assert!(!desk.os.system_info().windows[0].unsaved, "the drawer has it like this");
    let patched = desk.os.patch_app(agent(), "count", "x = 1").unwrap_err();
    assert!(patched.to_string().contains("compiled program"));
    desk.person("desktop", "os.undo", json!({}));
    assert_eq!(desk.model("count")["count"], 0);

    desk.person("desktop", "os.redo", json!({}));
    desk.open("one");
    // It leaves as the same program, and the limit that it has here goes with it.
    for (as_folder, path) in [(false, "apps/count.salmos"), (true, "apps/count/salmos.json")] {
        let export = json!({ "app": "count", "as_folder": as_folder });
        desk.person("one", "os.export_app", export);
        let exported = Package::read(&desk.read(path).unwrap()).unwrap();
        assert_eq!(program_in(&exported).unwrap().unwrap(), program);
        assert_eq!(
            (exported.id.as_str(), exported.may.words()),
            ("count", vec!["fs_write".into()])
        );
    }
    let again = desk.send(Actor::Human, "desktop", "os.import_app", package(&in_package(&program)));
    assert!(again.unwrap_err().to_string().contains("already, as `count`"));
    let broken = package(&in_package(b"no program"));
    assert!(desk.send(Actor::Human, "desktop", "os.import_app", broken).is_err());
}

#[test]
fn a_program_in_the_folder_with_the_apps_is_installed() {
    let folder = tempfile::tempdir().unwrap();
    std::fs::write(folder.path().join("counter.wasm"), counter(json!([]), json!([]))).unwrap();
    std::fs::write(folder.path().join("broken.wasm"), "x").unwrap();
    let (apps, problems) = find_apps(folder.path());
    assert_eq!((apps.len(), problems.len()), (1, 1));
    assert_eq!(apps[0].0.title, "Counter");
    let view = apps[0].1().unwrap().view();
    assert!(matches!(view, UiNode::Window { .. }));
}
