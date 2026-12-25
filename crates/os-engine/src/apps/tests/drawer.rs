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
    assert!(desk.text("drawer").contains("0 apps, and 1 not saved"));
    desk.click("drawer", "save");
    assert!(desk.text("drawer").contains("1 app") && !desk.text("drawer").contains(", and"));
    assert_eq!(desk.items("drawer", "pick"), ["Water"]);
    assert!(desk.text("drawer").contains("read files"));

    desk.act("drawer", "tags", Interaction::Submit("health, home".into()));
    assert_eq!(desk.items("drawer", "shelf"), ["All apps", "Not saved", "health", "home"]);
    desk.click("drawer", "export");
    assert_eq!(desk.file("apps/water.lua").unwrap(), format!("-- tags: health, home\n{WATER}"));
    assert!(desk.text("drawer").contains("Written to apps/water.lua"));

    desk.os.dispatch(Message::new(Actor::Human, "water", "os.close", json!({}))).unwrap();
    desk.os.search("wat");
    let found = desk.os.new_found().unwrap();
    let saved = found.iter().find(|found| found.detail == "Your app, health, home").unwrap();
    assert!(saved.by_name);
    desk.os.search("health");
    let found = desk.os.new_found().unwrap();
    assert!(found[0].title == "Water" && !found[0].by_name);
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
    assert!(shown.contains("It can read files") && shown.contains("glasses"), "{shown}");
    assert!(add(&mut desk));
    // Another app can't change what the person is looking at.
    let other = WATER.replace("glasses", "something else");
    let lie = json!({ "path": "shared/water.lua", "content": other });
    for (actor, name, payload) in [
        (agent(), "file_read", lie.clone()),
        (Actor::Remote("ana".into()), "file_read", lie),
        (agent(), "file", json!({ "index": 0 })),
    ] {
        let _ = desk.os.dispatch(Message::new(actor, "drawer", name, payload));
        assert!(desk.text("drawer").contains("glasses"), "{name}");
    }
    // What counts is what the person saw, not what is in the file now.
    std::fs::write(desk.home.path().join("shared/water.lua"), "app = {}").unwrap();
    desk.click("drawer", "add");
    assert_eq!(desk.items("drawer", "pick"), ["Water"]);
    desk.act("drawer", "pick", Interaction::Open(0));
    assert!(desk.text("water").contains("glasses"));
}

#[test]
fn the_side_and_the_words_choose_what_shows() {
    let mut desk = desk(&[]);
    for (id, title) in [("water", "Water"), ("sleep", "Sleep"), ("walk", "Walk")] {
        let code = WATER.replace("Water", title);
        desk.os.open_app_from_source(agent(), id, &code).unwrap();
    }
    desk.open("drawer");
    desk.click("drawer", "save");
    desk.act("drawer", "tags", Interaction::Submit("health".into()));
    // The new app is selected, and the others wait under "Not saved".
    desk.act("drawer", "shelf", Interaction::Pick(1));
    assert_eq!(desk.items("drawer", "pick").len(), 2);
    desk.click("drawer", "save");
    assert_eq!(desk.items("drawer", "pick").len(), 2);
    desk.act("drawer", "shelf", Interaction::Pick(2));
    assert_eq!(desk.items("drawer", "pick").len(), 1);

    desk.act("drawer", "shelf", Interaction::Pick(0));
    desk.act("drawer", "find", Interaction::Type("nothing".into()));
    assert!(desk.text("drawer").contains("No app has this name"));
    desk.act("drawer", "find", Interaction::Type("HEAL".into()));
    assert_eq!(desk.items("drawer", "pick").len(), 1);
}
