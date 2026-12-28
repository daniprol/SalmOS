//! Code, the way a person uses it, with real files.

use os_core::{Actor, Interaction, Message, UiNode};
use serde_json::{Value, json};

use super::{Desk, desk};

const MAIN: &str = "fn main() {\n    let milk = 1;\n    buy(milk);\n}\n";

/// Code with a folder that has two files in it.
fn code() -> Desk {
    let mut desk = desk(&[("shop/main.rs", MAIN), ("shop/list.csv", "milk,1\n"), ("a.txt", "a")]);
    desk.open("code");
    desk
}

/// Clicks on a row of the tree.
#[track_caller]
fn click(desk: &mut Desk, name: &str) {
    let row = desk.items("code", "tree").iter().position(|item| item == name).unwrap();
    desk.act("code", "tree", Interaction::Open(row));
}

/// Code with `shop/main.rs` on the screen.
fn code_with_main() -> Desk {
    let mut desk = code();
    click(&mut desk, "shop");
    click(&mut desk, "main.rs");
    desk
}

fn say(desk: &mut Desk, msg_type: &str, payload: Value) {
    desk.os.dispatch(Message::new(Actor::Human, "code", msg_type, payload)).unwrap();
}

/// The person selects something in the document.
fn select(desk: &mut Desk, line: usize, from: usize, to: usize) {
    let end = |letter| json!({ "line": line, "letter": letter });
    let selection = json!({ "from": end(from), "to": end(to) });
    let look = json!({ "id": "text", "first": 0, "count": 50, "selection": selection });
    say(desk, "os.look", look);
}

/// Types in the document.
fn replace_line(desk: &mut Desk, line: usize, old: &str, new: &str) {
    let Some(UiNode::Document { seen: Some(seen), .. }) = desk.window("code").find("text").cloned()
    else {
        panic!("no document")
    };
    let step = json!({ "step": "lines", "at": line, "old": [old], "new": [new] });
    say(desk, "os.edit", json!({ "id": "text", "version": seen.version, "steps": [step] }));
}

fn tabs(desk: &Desk) -> Value {
    desk.model("code")["tabs"].clone()
}

#[test]
fn folders_open_in_the_tree_and_files_in_tabs() {
    let mut desk = code();
    assert_eq!(desk.items("code", "tree"), ["shop", "a.txt"]);
    // The arrow keys only choose a row.
    desk.act("code", "tree", Interaction::Pick(0));
    assert_eq!(desk.items("code", "tree").len(), 2);
    click(&mut desk, "shop");
    assert_eq!(desk.items("code", "tree"), ["shop", "list.csv", "main.rs", "a.txt"]);
    click(&mut desk, "main.rs");
    click(&mut desk, "list.csv");
    assert!(desk.text("code").contains(r#""look":"table""#), "a CSV file is a table");
    desk.act("code", "tab", Interaction::Pick(0));
    assert!(desk.text("code").contains("buy(milk);"));
    desk.act("code", "tab", Interaction::Close(0));
    assert_eq!(tabs(&desk), json!(["shop/list.csv"]));
    // Delete is about the picked file, so it must be the one that shows now.
    assert_eq!(desk.model("code")["picked"], "shop/list.csv");
    click(&mut desk, "shop");
    assert_eq!(desk.items("code", "tree"), ["shop", "a.txt"]);
}

#[test]
fn what_is_typed_is_saved_without_a_button() {
    let mut desk = code_with_main();
    replace_line(&mut desk, 1, "    let milk = 1;", "    let milk = 2;");
    assert!(desk.text("code").contains("Not saved yet"));
    desk.pause(1100);
    assert!(desk.file("shop/main.rs").unwrap().contains("milk = 2"));
    assert!(!desk.text("code").contains("Not saved yet"));
}

#[test]
fn words_are_found_one_after_the_other() {
    let mut desk = code_with_main();
    say(&mut desk, "find", json!({}));
    desk.write("code", "find_words:1", "milk");
    let found = |desk: &Desk| {
        let model = desk.model("code");
        (model["find"]["index"].clone(), model["show"]["from"]["line"].clone())
    };
    assert!(desk.text("code").contains("1 of 2"));
    // More letters stay at the same place.
    assert_eq!(found(&desk), (json!(1), json!(2)));
    desk.act("code", "find_words:1", Interaction::Submit("milk".into()));
    assert_eq!(found(&desk), (json!(2), json!(3)));
    desk.click("code", "find_next");
    assert_eq!(found(&desk), (json!(1), json!(2)), "after the last one comes the first");
    desk.click("code", "find_previous");
    assert_eq!(found(&desk), (json!(2), json!(3)));
    desk.write("code", "find_words:1", "Milk");
    assert!(desk.text("code").contains("Nothing found"));
    desk.click("code", "find_close");
    assert!(desk.window("code").find("find_words:1").is_none());
}

#[test]
fn words_are_replaced_and_one_undo_takes_all_of_them_back() {
    let mut desk = code_with_main();
    say(&mut desk, "replace", json!({}));
    desk.write("code", "find_words:1", "milk");
    desk.write("code", "find_with", "bread");
    select(&mut desk, 1, 8, 12);
    desk.click("code", "replace_one");
    let once = MAIN.replacen("milk", "bread", 1);
    assert_eq!(desk.file("shop/main.rs").unwrap(), once);
    assert!(desk.text("code").contains("1 of 1"));

    desk.write("code", "find_words:1", "u");
    desk.write("code", "find_with", "uu");
    desk.click("code", "replace_all");
    assert_eq!(desk.file("shop/main.rs").unwrap(), once.replace('u', "uu"));
    desk.os("os.undo", json!({}));
    desk.os("os.undo", json!({}));
    assert_eq!(desk.file("shop/main.rs").unwrap(), MAIN);
}

#[test]
fn undo_is_about_the_files_and_the_code_of_the_app_and_never_closes_a_tab() {
    let mut desk = code_with_main();
    replace_line(&mut desk, 0, "fn main() {", "fn main() -> u8 {");
    desk.pause(2000);
    let patch = "local old = status; function status(m) return \"patched \" .. old(m) end";
    desk.os.patch_app(Actor::Agent("agent".into()), "code", patch).unwrap();
    click(&mut desk, "list.csv");
    assert!(desk.text("code").contains("patched"));
    desk.os("os.undo", json!({}));
    assert!(!desk.text("code").contains("patched"));
    desk.os("os.undo", json!({}));
    assert_eq!(desk.file("shop/main.rs").unwrap(), MAIN);
    assert_eq!(tabs(&desk), json!(["shop/main.rs", "shop/list.csv"]));
    desk.os("os.redo", json!({}));
    desk.os("os.redo", json!({}));
    assert!(desk.text("code").contains("patched"));
    assert_eq!(tabs(&desk), json!(["shop/main.rs", "shop/list.csv"]));
}

#[test]
fn a_line_that_is_found_in_any_file_opens_there() {
    let mut desk = code();
    desk.act("code", "search", Interaction::Submit("milk".into()));
    desk.pause(0);
    assert!(desk.os.run_until_idle(std::time::Duration::from_secs(20)));
    let expected =
        ["shop/list.csv", "1  milk,1", "shop/main.rs", "2  let milk = 1;", "3  buy(milk);"];
    assert_eq!(desk.items("code", "hit"), expected);
    desk.act("code", "hit", Interaction::Open(4));
    let model = desk.model("code");
    assert_eq!(
        (&model["path"], &model["show"]["from"]),
        (&json!("shop/main.rs"), &json!({ "line": 3, "letter": 9 }))
    );
    desk.write("code", "search", "");
    assert!(desk.window("code").find("tree").is_some());
}

#[test]
fn a_new_file_never_takes_the_place_of_another_one() {
    let mut desk = code();
    click(&mut desk, "shop");
    desk.click("code", "new_file");
    for refused in ["", "main.rs", "Main.rs", "x/y", ".."] {
        desk.act("code", "value:1", Interaction::Submit(refused.into()));
        assert_eq!(tabs(&desk), json!([]), "{refused:?}");
    }
    assert_eq!(desk.file("shop/main.rs").unwrap(), MAIN);
    desk.act("code", "value:1", Interaction::Submit("new.py".into()));
    assert_eq!(desk.file("shop/new.py").unwrap(), "");
    assert_eq!(tabs(&desk), json!(["shop/new.py"]));

    say(&mut desk, "rename", json!({}));
    desk.act("code", "value:2", Interaction::Submit("old.py".into()));
    assert_eq!((desk.file("shop/new.py"), desk.file("shop/old.py")), (None, Some("".into())));
    assert_eq!(tabs(&desk), json!(["shop/old.py"]));
    say(&mut desk, "delete", json!({}));
    assert_eq!((desk.file("shop/old.py"), tabs(&desk)), (None, json!([])));
}

#[test]
fn a_file_opens_from_elsewhere_at_a_line_and_is_there_again_in_the_next_window() {
    let mut desk = desk(&[("shop/main.rs", MAIN)]);
    desk.os("os.open_path", json!({ "arg": "shop/main.rs", "line": 3 }));
    let model = desk.model("code");
    assert_eq!(
        (&model["path"], &model["show"]["from"]["line"]),
        (&json!("shop/main.rs"), &json!(3))
    );
    say(&mut desk, "os.close", json!({}));
    desk.open("code");
    let next = desk.os.desktop().focused.unwrap();
    assert_eq!(desk.model(&next)["tabs"], json!(["shop/main.rs"]));
    assert!(desk.text(&next).contains("buy(milk);"), "the file is open again");
}

#[test]
fn a_closed_file_is_held_no_more_and_nothing_that_was_typed_is_lost() {
    let mut desk = code_with_main();
    click(&mut desk, "list.csv");
    desk.act("code", "tab", Interaction::Pick(0));
    replace_line(&mut desk, 1, "    let milk = 1;", "    let milk = 2;");
    desk.act("code", "tab", Interaction::Close(0));
    assert!(desk.file("shop/main.rs").unwrap().contains("milk = 2"));
    assert_eq!(tabs(&desk), json!(["shop/list.csv"]));

    assert_eq!(held(&desk), json!([["code", "shop/list.csv"]]));

    // The cross of a tab that doesn't show leaves the other one as it is.
    click(&mut desk, "main.rs");
    desk.act("code", "tab", Interaction::Close(0));
    assert_eq!(tabs(&desk), json!(["shop/main.rs"]));
    assert!(desk.text("code").contains("let milk = 2;"));
}

/// The documents that the OS holds, and for which windows.
fn held(desk: &Desk) -> Value {
    desk.os.store.value("documents").unwrap().unwrap()
}

#[test]
fn a_file_is_held_as_long_as_another_tab_is_compared_with_it() {
    let mut desk = code_with_main();
    say(&mut desk, "open_file", json!({ "path": "a.txt", "against": "shop/main.rs" }));
    desk.act("code", "tab", Interaction::Pick(0));
    desk.act("code", "tab", Interaction::Close(0));
    assert_eq!(tabs(&desk), json!(["a.txt"]));
    assert_eq!(held(&desk), json!([["code", "a.txt"], ["code", "shop/main.rs"]]));
    desk.act("code", "tab", Interaction::Close(0));
    assert_eq!(held(&desk), json!([]));
}

#[test]
fn a_closed_file_that_can_not_be_saved_stays() {
    let mut desk = code_with_main();
    replace_line(&mut desk, 1, "    let milk = 1;", "    let milk = 2;");
    // Where the folder was is a file now, so there is no place for it.
    std::fs::remove_dir_all(desk.home.join("shop")).unwrap();
    std::fs::write(desk.home.join("shop"), "").unwrap();
    desk.act("code", "tab", Interaction::Close(0));
    assert_eq!(held(&desk), json!([["code", "shop/main.rs"]]));
    assert!(desk.text("code").contains(r#""style":"error""#), "and the window says so");

    std::fs::remove_file(desk.home.join("shop")).unwrap();
    say(&mut desk, "open_file", json!({ "path": "shop/main.rs" }));
    assert!(desk.text("code").contains("let milk = 2;"));
}

/// What an app does that shows where something is in a file.
const TRACE: &str = r#"
app = { title = "Trace", capabilities = { "fs_read" } }
function init() return { error = "" } end
function update(m, msg)
  if msg.type == "go" then return m, { cmd.open(msg.arg, 3) } end
  if msg.type == "later" then return m, { cmd.schedule(0, "go", { arg = "shop/main.rs" }) } end
  if msg.type == "effect_failed" then m.error = msg.error end
  return m
end
function view(m)
  return Window("Trace", { Button("go:shop/main.rs", "Go"), Button("go:gone.rs", "Gone"), Button("later", "Later") })
end"#;

#[test]
fn another_app_opens_a_file_in_code_at_its_line() {
    let mut desk = code();
    desk.os.open_app_from_source(Actor::Human, "trace", TRACE).unwrap();
    desk.click("trace", "go:gone.rs");
    assert!(desk.model("trace")["error"].as_str().unwrap().contains("gone.rs"));
    // It never comes by itself.
    desk.click("trace", "later");
    desk.pause(10);
    assert!(desk.model("trace")["error"].as_str().unwrap().contains("clicked"));
    assert_eq!(tabs(&desk), json!([]));

    desk.click("trace", "go:shop/main.rs");
    let window = desk.os.desktop().focused.unwrap();
    assert_eq!(desk.model(&window)["path"], "shop/main.rs");
    assert_eq!(desk.model(&window)["show"]["from"], json!({ "line": 3, "letter": 1 }));
}

#[test]
fn an_app_can_only_open_what_it_may_read_itself() {
    let mut desk = code();
    let limited = TRACE.replace("{ title =", r#"{ folders = { "notes" }, title ="#);
    let blind = TRACE.replace(r#""fs_read""#, "");
    for (id, source, why) in [("limited", limited, "own folders"), ("blind", blind, "fs_read")] {
        desk.os.open_app_from_source(Actor::Human, id, &source).unwrap();
        desk.click(id, "go:shop/main.rs");
        assert!(desk.model(id)["error"].as_str().unwrap().contains(why), "{id}");
        assert_eq!(tabs(&desk), json!([]));
    }
}
