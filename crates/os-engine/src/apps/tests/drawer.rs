//! The app drawer, only through what is on the screen.

use super::*;
use crate::harness::agent;

const WATER: &str = "app = { title = 'Water', icon = 'todo', capabilities = { 'fs_read' } }
function update(m) end
function view(m) return Window('Water', { Text('glasses') }) end";

fn settle(desk: &mut Desk) {
    assert!(desk.os.run_until_idle(Duration::from_secs(20)));
}

#[test]
fn an_app_is_saved_tagged_found_and_exported() {
    let mut desk = desk(&[]);
    desk.os.open_app_from_source(agent(), "water", WATER).unwrap();
    desk.open("drawer");
    assert!(desk.text("drawer").contains("Water is not saved"));
    desk.click("drawer", "save:water");
    assert!(!desk.text("drawer").contains("not saved"));
    assert_eq!(desk.items("drawer", "pick"), ["Water"]);
    assert!(desk.text("drawer").contains("read files"));

    desk.act("drawer", "pick", Interaction::Pick(0));
    desk.click("drawer", "edit_tags");
    desk.act("drawer", "tags", Interaction::Submit("health, home".into()));
    assert_eq!(desk.items("drawer", "tag"), ["All apps", "health", "home"]);
    desk.click("drawer", "export");
    assert_eq!(desk.file("apps/water.lua").unwrap(), format!("-- tags: health, home\n{WATER}"));
    assert!(desk.text("drawer").contains("Written to apps/water.lua"));

    desk.os.dispatch(Message::new(Actor::Human, "water", "os.close", json!({}))).unwrap();
    desk.os.search("wat");
    let found = desk.os.new_found().unwrap();
    let saved = found.iter().find(|found| found.detail == "Your app, health, home").unwrap();
    assert!(saved.by_name);
    desk.click("drawer", "remove");
    assert!(desk.window("drawer").find("pick").is_none());
}

#[test]
fn a_file_is_shown_before_it_becomes_an_app() {
    let mut desk = desk(&[
        ("shared/water.lua", WATER),
        ("broken.lua", "function ("),
        ("lua.txt", "about .lua files"),
    ]);
    desk.open("drawer");
    desk.click("drawer", "import");
    settle(&mut desk);
    assert_eq!(desk.items("drawer", "file"), ["broken.lua", "shared/water.lua"]);
    desk.act("drawer", "file", Interaction::Pick(0));
    assert!(desk.text("drawer").contains("This is no app"));
    let add = |desk: &mut Desk| match desk.window("drawer").find("add") {
        Some(UiNode::Button { disabled, .. }) => !disabled,
        _ => false,
    };
    assert!(!add(&mut desk));

    desk.act("drawer", "file", Interaction::Pick(1));
    let shown = desk.text("drawer");
    assert!(shown.contains("It can: read files") && shown.contains("glasses"), "{shown}");
    assert!(add(&mut desk));
    // What counts is what the person saw, not what is in the file now.
    std::fs::write(desk.home.path().join("shared/water.lua"), "app = {}").unwrap();
    desk.click("drawer", "add");
    assert_eq!(desk.items("drawer", "pick"), ["Water"]);
    desk.act("drawer", "pick", Interaction::Open(0));
    assert!(desk.text("water").contains("glasses"));
}
