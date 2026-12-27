//! The app drawer, only through what is on the screen.

use super::*;
use crate::harness::agent;
use crate::runtime::test_app::lua_file;
use crate::services::tests::connect_with;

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
    let package = Package::read(&desk.file("apps/water.salmos").unwrap()).unwrap();
    assert_eq!((package.code(), package.tags.join(" ")), (Some(WATER), "health home".into()));
    assert!(desk.text("drawer").contains("Written to apps/water.salmos"));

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
    assert!(
        shown.contains("Read the files in your SalmOS folder") && shown.contains("glasses"),
        "{shown}"
    );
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
    std::fs::write(desk.home.join("shared/water.lua"), "app = {}").unwrap();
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

/// A desk where each link leads to an app with these abilities, on the site `real.example`.
fn desk_with_link(app: &'static str) -> Desk {
    let mut desk = desk(&[]);
    connect_with(&mut desk.os, &[]);
    desk.os.package_reader = Some(Arc::new(move |link| match link {
        "a.example/water.lua" => {
            let source = PackageSource::Link { address: link.into(), site: "real.example".into() };
            Ok((Package::of_file("water.lua", app)?, source))
        }
        _ => Err(OsError::Web("no such file".into())),
    }));
    desk.open("drawer");
    desk.click("drawer", "import");
    settle(&mut desk);
    desk
}

#[test]
fn a_link_shows_what_the_app_may_do_before_it_is_added() {
    let mut desk = desk_with_link(
        "app = { title = 'Water', capabilities = { 'shell' }, services = { 'github.get_me', 'x.y' } }
        function update(m) end
        function view(m) return Window('Water', { Text('glasses') }) end",
    );
    desk.act("drawer", "link", Interaction::Submit("a.example/other.lua".into()));
    settle(&mut desk);
    assert!(desk.text("drawer").contains("no such file"));

    desk.act("drawer", "link", Interaction::Submit(" a.example/water.lua ".into()));
    assert!(desk.text("drawer").contains("Reading the link"));
    settle(&mut desk);
    let shown = desk.text("drawer");
    for part in [
        "From real.example",
        "Run commands on this computer",
        "GitHub: ",
        "Only after you connect GitHub",
        "Use x.y",
        "SalmOS doesn't know this",
        "-- may: shell, github.get_me, x.y",
        "glasses",
    ] {
        assert!(shown.contains(part), "{part}: {shown}");
    }
    assert!(!shown.contains("no such file"), "the old error is gone");
    // An agent that looks at the drawer reads the words of a stranger, before and after.
    assert_eq!(desk.os.foreign_in("drawer").len(), 1);
    desk.click("drawer", "add");
    assert_eq!(desk.items("drawer", "pick"), ["Water"]);
    assert!(desk.text("drawer").contains("With content from real.example"));
    assert_eq!(desk.os.foreign_in("drawer").len(), 1);

    // The person's own apps stay their own, although the drawer has the other one too.
    let mine = WATER.replace("Water", "Mine");
    let id = desk.os.open_app_from_source(agent(), "mine", &mine).unwrap();
    desk.os.dispatch(Message::new(Actor::Human, &id, "os.save_app", json!({}))).unwrap();
    for (index, marks) in [(0, 0), (1, 1)] {
        desk.act("drawer", "pick", Interaction::Pick(index));
        desk.click("drawer", "export");
        let path = ["apps/mine.salmos", "apps/water.salmos"][index];
        assert_eq!(desk.os.foreign_file(path).len(), marks, "{path}");
    }
}

#[test]
fn only_the_person_opens_a_link_and_only_the_os_answers() {
    let mut desk = desk_with_link(WATER);
    let submit = json!({ "value": "a.example/water.lua", "submit": true });
    let mut lie = lua_file("water", WATER);
    lie["address"] = json!("a.example/water.lua");
    for actor in [agent(), Actor::Remote("ana".into())] {
        for (name, payload) in [("link", &submit), ("package_read", &lie)] {
            let message = Message::new(actor.clone(), "drawer", name, payload.clone());
            let _ = desk.os.dispatch(message);
            settle(&mut desk);
            assert!(!desk.text("drawer").contains("glasses"), "{actor} {name}");
        }
    }
}
