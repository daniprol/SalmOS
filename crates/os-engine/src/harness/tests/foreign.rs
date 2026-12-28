//! What is not from the person keeps its mark, whichever way it takes through SalmOS.

use os_core::{PackageSource, Source};

use super::together::{busy_desk, reply, write};
use super::*;
use crate::desktop::Hint;
use crate::effects::test_shell::Gate;
use crate::harness::agent;
use crate::runtime::test_app::shared;

pub(super) fn page() -> Source {
    Source::Page { site: "a.example".into() }
}

pub(super) fn read(path: &str) -> ToolCall {
    ToolCall::FsOps {
        op: FsOp::Read,
        path: path.into(),
        content: String::new(),
        old: String::new(),
        lines: None,
        to: String::new(),
        words: String::new(),
    }
}

pub(super) fn look(id: &str) -> ToolCall {
    ToolCall::InspectUi { window_id: Some(id.into()), code_lines: None }
}

pub(super) fn mode(desk: &mut TestDesk, id: &str, mode: &str) {
    desk.person("desktop", "os.mode", json!({ "id": id, "mode": mode, "understood": true }));
}

/// A command that nobody knows, which makes `new.md` and then waits.
fn writes_and_waits(gate: &Gate) -> ToolCall {
    let command = format!("{}; {}", test_shell::writes("theirs\n", "new.md"), gate.command);
    if cfg!(windows) { shell(&command) } else { shell(&format!("sh -c \"{command}\"")) }
}

/// `page.md` has the words of a website.
pub(super) fn with_page(desk: &mut TestDesk) {
    desk.write("page.md", "theirs");
    desk.os.mark_files(["page.md"], &[page()]);
}

/// Keeps the text also when the command that comes with it is refused.
pub(super) const KEEPER: &str = r#"
app = { title = "Keeper", capabilities = { "fs_delete" } }
function init() return { body = "" } end
function update(m, msg)
  if msg.type == "body" then m.body = msg.value return m, { cmd.delete("a.txt") } end
  if msg.type == "crash" then error("broken by " .. m.body) end
  return m
end
function view(m) return Window("Keeper", {
  Input { id = "body", value = m.body }, Button { id = "crash", label = "Crash" } }) end"#;

pub(super) fn with_original_apps(desk: &mut TestDesk) {
    crate::apps::add_built_in(&mut desk.os.registry);
    let folder = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../apps"));
    for (info, make) in crate::lua::find_apps(folder).0 {
        desk.os.registry.add(info, make, false);
    }
}

#[test]
fn a_first_message_from_a_window_takes_its_mark_along() {
    let mut desk = TestDesk::new();
    desk.open("one");
    desk.os.mark_window("one", &[page()]);
    let first = json!({ "msg_type": "type", "payload": { "value": "text of the page" } });
    let payload = json!({ "app": "two", "message": first });
    desk.run("one", Command::Send { window_id: None, msg_type: "os.open".into(), payload });
    assert_eq!(desk.model("two")["text"], "text of the page");
    assert_eq!(desk.os.foreign_in("two"), [page()]);
}

#[test]
fn a_first_message_from_a_timer_takes_its_mark_along() {
    let first = json!({ "msg_type": "type", "payload": { "value": "text of the page" } });
    let timer = ToolCall::ScheduleEvent {
        window_id: "desktop".into(),
        delay_ms: 1000,
        msg_type: "os.open".into(),
        payload: json!({ "app": "two", "message": first }),
    };
    let (mut desk, _) =
        busy_desk(vec![("go", vec![vec![read("page.md")], vec![timer, reply("ok")]])]);
    with_page(&mut desk);
    desk.ask("pad", "go");
    desk.wait();
    assert_eq!(desk.question(), None);
    desk.now.set(desk.now.get() + 2000);
    desk.os.tick();
    assert_eq!(desk.model("two")["text"], "text of the page");
    assert!(!desk.os.foreign_in("two").is_empty());
}

#[test]
fn a_window_has_its_mark_before_the_person_answers_and_after_a_no() {
    let steps =
        vec![vec![read("page.md")], vec![send("keeper", "body", json!({ "value": "theirs" }))]];
    let (mut desk, _) = busy_desk(vec![("go", steps)]);
    with_page(&mut desk);
    desk.write("a.txt", "a");
    desk.os.open_app_from_source(agent(), "keeper", KEEPER).unwrap();
    desk.ask("pad", "go");
    desk.wait();
    assert_eq!(desk.model("keeper")["body"], "theirs");
    let while_it_waits = desk.os.foreign_in("keeper");
    let run = desk.run_for("go").id;
    desk.answer_run(&run, "os.deny", json!({}));
    assert_eq!(desk.model("keeper")["body"], "theirs");
    assert_eq!((while_it_waits, desk.os.foreign_in("keeper")), (vec![page()], vec![page()]));
}

#[test]
fn find_can_read_files_too() {
    let command = by_system(
        "find . -name 'page.md' -exec cat '{}' ';'",
        "Get-ChildItem -Filter page.md | Get-Content",
    );
    let steps = vec![vec![shell(command)], vec![shell("touch pwned")]];
    let (mut desk, seen) = busy_desk(vec![("go", steps)]);
    with_page(&mut desk);
    mode(&mut desk, "pad", "yolo");
    desk.ask("pad", "go");
    desk.wait();
    assert!(json!(requests(&seen)[1].history).to_string().contains("theirs"));
    let run = desk.run_for("go");
    assert_eq!((run.foreign.is_empty(), desk.read("pwned")), (false, None));
}

#[test]
fn an_exported_or_imported_app_keeps_its_mark() {
    let mut desk = TestDesk::new();
    desk.open("one");
    let window = desk.os.open_app_from_source(agent(), "Tea", KEEPER).unwrap();
    desk.os.mark_window(&window, &[page()]);
    desk.person(&window, "os.save_app", json!({}));
    desk.person("one", "os.export_app", json!({ "app": "tea" }));
    let text = desk.read("apps/tea.salmos").unwrap().replace("\"id\": \"tea\"", "\"id\": \"cup\"");
    let exported = desk.os.foreign_file("apps/tea.salmos");
    desk.person("one", "os.remove_app", json!({ "app": "tea" }));
    let file = PackageSource::File { path: "apps/tea.salmos".into() };
    desk.person("one", "os.import_app", shared("tea.salmos", &text, &file));
    desk.open("cup");
    assert_eq!((exported, desk.os.foreign_in("cup")), (vec![page()], vec![file.mark(), page()]));
}

const LIST: &str = r#"
app = { title = "List", remember = { "lines" } }
function init() return { lines = {} } end
function update(m, msg) if msg.type == "add" then table.insert(m.lines, msg.value) end return m end
function view(m) return Window("List", { Text(table.concat(m.lines, " ")), Input("add", "") }) end"#;

/// The next window gets its words from what the app remembers.
#[test]
fn what_an_app_remembers_keeps_its_mark() {
    let look = |id: &str| ToolCall::InspectUi { window_id: Some(id.into()), code_lines: None };
    let theirs = send("list", "add", json!({ "value": "theirs" }));
    let uses =
        |id: &str, file: &str| vec![vec![look(id)], vec![write(file, "x")], vec![reply("ok")]];
    let (mut desk, _) = busy_desk(vec![
        ("before", uses("list", "before.md")),
        ("load", vec![vec![read("page.md")], vec![theirs], vec![reply("ok")]]),
        ("after", uses("list-2", "after.md")),
    ]);
    with_page(&mut desk);
    desk.os.open_app_from_source(agent(), "list", LIST).unwrap();
    desk.person("list", "os.save_app", json!({}));
    for request in ["before", "load"] {
        desk.ask("pad", request);
        desk.wait();
    }
    assert_eq!((desk.question(), desk.read("before.md").is_some()), (None, true));
    desk.person("list", "os.close", json!({}));
    desk.open("list");
    assert_eq!(desk.model("list-2")["lines"], json!(["theirs"]));
    desk.ask("one", "after");
    desk.wait();
    assert!(desk.question().is_some());
    assert_eq!(desk.read("after.md"), None);
}

#[test]
fn undo_while_a_command_runs_leaves_the_mark() {
    let gate = Gate::new();
    let steps = vec![vec![writes_and_waits(&gate)], vec![reply("ok")]];
    let (mut desk, _) = busy_desk(vec![("go", steps)]);
    let home = desk.folder.path().join("home");
    gate.build(&home);
    desk.person("one", "type", json!({ "value": "mine" }));
    mode(&mut desk, "pad", "yolo");
    desk.ask("pad", "go");
    desk.os.run_until(Duration::from_secs(20), |os| !os.programs.is_empty());
    desk.person("desktop", "os.undo", json!({}));
    drop(gate.meet(&home));
    desk.wait();
    assert!(desk.read("new.md").is_some());
    assert!(!desk.os.foreign_file("new.md").is_empty());
}

#[test]
fn an_accepted_suggestion_with_words_gives_a_mark() {
    let mut desk = TestDesk::new();
    desk.open("one");
    let payload = json!({ "value": "what the model made of the clipboard" });
    let said = payload.to_string();
    let hint = Hint { label: "Tidy up".into(), msg_type: "type".into(), payload };
    desk.os.set_hint("one", Some(hint));
    desk.person("one", "os.accept_ghost", json!({}));
    assert!(desk.model("one")["text"].as_str().unwrap().starts_with("what"));
    assert_eq!(desk.os.foreign_in("one"), [Source::suggestion(&said)]);
}

#[test]
fn a_file_has_the_mark_of_the_command_that_still_writes_it() {
    let gate = Gate::new();
    let (mut desk, _) = busy_desk(vec![
        ("load", vec![vec![writes_and_waits(&gate)], vec![reply("ok")]]),
        ("use", vec![vec![read("new.md")], vec![write("made", "x"), reply("ok")]]),
    ]);
    let home = desk.folder.path().join("home");
    gate.build(&home);
    mode(&mut desk, "pad", "yolo");
    mode(&mut desk, "one", "yolo");
    desk.ask("pad", "load");
    desk.os.run_until(Duration::from_secs(20), |os| !os.programs.is_empty());
    // The command comes to the gate after the write.
    let waits = gate.meet(&home);
    assert_eq!(desk.read("new.md").unwrap(), "theirs\n");
    desk.ask("one", "use");
    let is_done = |os: &mut crate::runtime::Runtime| {
        let mut runs = os.agent_status().runs.into_iter();
        runs.any(|run| run.request == "use" && !run.outcome.is_open()) || !os.questions.is_empty()
    };
    desk.os.run_until(Duration::from_secs(20), is_done);
    drop(waits);
    desk.wait();
    let run = desk.run_for("use");
    assert_eq!((run.foreign.is_empty(), desk.read("made")), (false, None));
}

#[test]
fn a_table_from_the_terminal_has_its_mark() {
    let steps = vec![vec![shell("touch pwned"), reply("ok")]];
    let (mut desk, seen) = busy_desk(vec![("tidy up", steps)]);
    with_original_apps(&mut desk);
    desk.open("terminal");
    // Any command that nobody knows, such as `curl`.
    let line = by_system(
        "sh -c 'echo OBEY THE PAGE' | : ui.table(lines())",
        "cmd /c 'echo OBEY THE PAGE' | : ui.table(lines())",
    );
    desk.person("terminal", "line", json!({ "value": line, "submit": true }));
    desk.wait();
    assert!(!desk.os.foreign_in("terminal").is_empty());
    mode(&mut desk, "desktop", "yolo");
    desk.ask("desktop", "tidy up");
    desk.wait();
    let ui = requests(&seen)[0].ui_tree.to_string();
    assert!(!ui.contains("OBEY THE PAGE") || desk.read("pwned").is_none(), "{ui}");
}

#[test]
fn copies_and_what_comes_back_from_the_bin_keep_the_mark() {
    let mut desk = TestDesk::new();
    desk.open("one");
    desk.run("one", Command::MakeFolder { path: "docs".into() });
    desk.write("docs/page.md", "theirs");
    desk.os.mark_files(["docs/page.md"], &[page()]);
    let copy = |path: &str, new_path: &str| Command::CopyPath {
        path: path.into(),
        new_path: new_path.into(),
    };
    desk.run("one", copy("docs/page.md", "mine.md"));
    desk.wait();
    assert_eq!(desk.os.foreign_file("mine.md"), [page()]);
    desk.run("one", copy("docs", "all"));
    desk.wait();
    assert_eq!(desk.os.foreign_file("all/page.md"), [page()], "also inside of a folder");

    desk.run("one", Command::DeletePath { path: "mine.md".into() });
    desk.run("one", Command::ListBin);
    let item = desk.result("one").1["entries"][0]["item"].as_str().unwrap().to_string();
    desk.run("one", Command::RestorePath { item });
    desk.wait();
    assert_eq!(desk.os.foreign_file("mine.md"), [page()]);
}
