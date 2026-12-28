//! The app drawer, only through what is on the screen.

use super::*;
use crate::harness::agent;
use crate::runtime::test_app::lua_file;
use crate::services::tests::connect_with;
use crate::wasm::tests::{counter, in_package};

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
    assert!(desk.text("drawer").contains("0 apps"));
    desk.click("drawer", "save");
    assert!(desk.text("drawer").contains("1 app"));
    assert_eq!(desk.items("drawer", "pick"), ["Water"]);
    let may = |desk: &mut Desk| desk.os.system_info().saved_apps.remove(0).may.words();
    assert!(desk.text("drawer").contains("all of your SalmOS folder"));
    desk.act("drawer", "allow:0", Interaction::Toggle(false));
    assert!(may(&mut desk).is_empty());
    assert!(desk.text("drawer").contains("Read files"), "it can be given back");
    desk.act("drawer", "allow:0", Interaction::Toggle(true));
    assert_eq!(may(&mut desk), ["fs_read"]);

    desk.act("drawer", "tags", Interaction::Submit("health, home".into()));
    assert_eq!(
        desk.items("drawer", "shelf"),
        ["Your apps", "Skills", "Not saved", "health", "home"]
    );
    desk.click("drawer", "share");
    desk.click("drawer", "export");
    let package = Package::read(&desk.file("apps/water.salmos").unwrap()).unwrap();
    assert_eq!((package.code(), package.tags.join(" ")), (Some(WATER), "health home".into()));
    assert!(desk.text("drawer").contains("Written to apps/water.salmos"));
    desk.click("drawer", "back");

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
    assert!(desk.window("drawer").find("get").is_none());
    desk.click("drawer", "back");

    desk.act("drawer", "file", Interaction::Pick(1));
    let shown = desk.text("drawer");
    assert!(shown.contains("Read files") && shown.contains("your SalmOS folder"), "{shown}");
    assert!(!shown.contains("glasses"));
    desk.click("drawer", "code");
    assert!(desk.text("drawer").contains("glasses"));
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
    desk.click("drawer", "get");
    assert_eq!(desk.items("drawer", "pick"), ["Water"]);
    desk.act("drawer", "pick", Interaction::Open(0));
    assert!(desk.text("water").contains("glasses"));
}

#[test]
fn a_compiled_app_is_shown_tried_and_added_too() {
    let program = counter(json!(["fs_write", "shell"]), json!([]));
    let (good, bad) = (in_package(&program), in_package(b"no program"));
    let mut desk = desk(&[("bad.salmos", &bad), ("good.salmos", &good)]);
    desk.open("drawer");
    desk.click("drawer", "import");
    settle(&mut desk);
    desk.act("drawer", "file", Interaction::Pick(0));
    let shown = desk.text("drawer");
    assert!(
        shown.contains("This is no app") && shown.contains("the program of this app"),
        "{shown}"
    );
    desk.click("drawer", "back");
    desk.act("drawer", "file", Interaction::Pick(1));
    let shown = desk.text("drawer");
    for part in ["Counter", "version 1.0", "Write files", "a compiled program"] {
        assert!(shown.contains(part), "{part} in {shown}");
    }
    assert!(!shown.contains("Run commands") && desk.window("drawer").find("code").is_none());
    desk.click("drawer", "try");
    desk.click("trial-app", "add:1");
    desk.click("drawer", "get");
    assert_eq!(desk.items("drawer", "pick"), ["Counter"]);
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
    desk.choose("drawer", "shelf", "Not saved");
    assert_eq!(desk.items("drawer", "pick").len(), 2);
    desk.click("drawer", "save");
    assert_eq!(desk.items("drawer", "pick").len(), 2);
    desk.choose("drawer", "shelf", "health");
    assert_eq!(desk.items("drawer", "pick").len(), 1);

    desk.choose("drawer", "shelf", "Your apps");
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
    desk
}

#[test]
fn a_link_shows_what_the_app_may_do_before_it_is_added() {
    let mut desk = desk_with_link(
        "app = { title = 'Water', capabilities = { 'shell' }, services = { 'github.get_me', 'x.y' } }
        function update(m) end
        function view(m) return Window('Water', { Text('glasses') }) end",
    );
    desk.act("drawer", "find", Interaction::Submit("a.example/other.lua".into()));
    settle(&mut desk);
    assert!(desk.text("drawer").contains("no such file"));

    desk.act("drawer", "find", Interaction::Submit(" a.example/water.lua ".into()));
    assert!(desk.text("drawer").contains("Looking at a.example/water.lua"));
    settle(&mut desk);
    desk.click("drawer", "code");
    let shown = desk.text("drawer");
    for part in [
        "from real.example",
        "Run commands on this computer",
        "GitHub: ",
        "after you connect GitHub",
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
    desk.click("drawer", "get");
    assert_eq!(desk.items("drawer", "pick"), ["Water"]);
    assert!(desk.text("drawer").contains("from real.example"));
    assert_eq!(desk.os.foreign_in("drawer").len(), 1);

    // The person's own apps stay their own, although the drawer has the other one too.
    let mine = WATER.replace("Water", "Mine");
    let id = desk.os.open_app_from_source(agent(), "mine", &mine).unwrap();
    desk.os.dispatch(Message::new(Actor::Human, &id, "os.save_app", json!({}))).unwrap();
    for (index, marks) in [(0, 0), (1, 1)] {
        desk.act("drawer", "pick", Interaction::Pick(index));
        desk.click("drawer", "share");
        desk.click("drawer", "export");
        desk.click("drawer", "back");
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
        for (name, payload) in [("find", &submit), ("package_read", &lie)] {
            let message = Message::new(actor.clone(), "drawer", name, payload.clone());
            let _ = desk.os.dispatch(message);
            settle(&mut desk);
            assert!(desk.window("drawer").find("get").is_none(), "{actor} {name}");
        }
    }
}

#[test]
fn a_package_opens_with_a_double_click_and_can_be_tried_first() {
    let package = json!({
        "id": "water", "name": "Water", "version": "1.2", "about": "How much you drink",
        "may": ["fs_write"], "data": { "glasses": [1, 2] },
        "files": { "app.lua": "app = { title = 'Water', capabilities = { 'fs_write' }, remember = { 'glasses' } }
            function init() return { glasses = {} } end
            function update(m, msg) if msg.type == 'go' then return m, { cmd.write_file('own.txt', 'x') } end end
            function view(m) return Window('Water', { Text(#m.glasses .. ' glasses'), Button('go', 'Go') }) end" },
    });
    let mut desk = desk(&[("got/water.salmos", &package.to_string())]);
    desk.os("os.open_path", json!({ "path": "got/water.salmos" }));
    settle(&mut desk);
    let shown = desk.text("drawer");
    for part in ["version 1.2", "How much you drink", "Write files", "It comes with data"] {
        assert!(shown.contains(part), "{part}: {shown}");
    }
    desk.click("drawer", "try");
    assert!(desk.text("trial-app").contains("2 glasses"));
    desk.click("trial-app", "go");
    settle(&mut desk);
    assert_eq!(desk.file("own.txt"), None, "only a practice file");
    assert!(desk.os.saved_apps().is_empty());
    // The next trial takes the place of this one.
    desk.click("drawer", "try");
    assert_eq!(desk.os.windows.iter().filter(|window| window.trial.is_some()).count(), 1);

    desk.click("drawer", "get");
    assert!(desk.text("drawer").contains("glasses: 2"));
    desk.click("drawer", "share");
    desk.click("drawer", "export_folder");
    let manifest = Package::read(&desk.file("apps/water/salmos.json").unwrap()).unwrap();
    assert!(manifest.data.is_none() && manifest.files.is_empty());
    assert!(desk.file("apps/water/app.lua").unwrap().starts_with("app = {"));
    desk.act("drawer", "with_data", Interaction::Toggle(true));
    desk.click("drawer", "export");
    let whole = Package::read(&desk.file("apps/water.salmos").unwrap()).unwrap();
    assert_eq!(whole.data, Some(json!({ "glasses": [1, 2] })));
}

#[test]
fn the_drawer_shows_what_the_person_said_yes_to_and_takes_it_back() {
    let mut desk = desk(&[]);
    connect_with(&mut desk.os, &["service.github"]);
    let reader = "app = { title = 'Reader', services = { 'github.list_issues' } }
        function update(m, msg)
          if msg.type == 'go' then return m, { cmd.use_service('github.list_issues') } end
        end
        function view(m) return Window('Reader', { Button('go', 'Go') }) end";
    desk.os.open_app_from_source(agent(), "reader", reader).unwrap();
    desk.open("drawer");
    desk.click("drawer", "save");
    assert!(desk.text("drawer").contains("asks you once for all that it reads there"));
    assert!(desk.window("drawer").find("ask_again:github").is_none());

    desk.click("reader", "go");
    let id = desk.os.desktop().questions[0].id().unwrap().to_string();
    desk.os("os.permit", json!({ "arg": id, "always": true }));
    settle(&mut desk);
    assert!(desk.text("drawer").contains("without a question, because you said yes"));
    desk.click("drawer", "ask_again:github");
    assert!(desk.window("drawer").find("ask_again:github").is_none());
    assert_eq!(desk.os.system_info().saved_apps[0].may.services, ["github.list_issues"]);
    desk.click("reader", "go");
    assert_eq!(desk.os.desktop().questions.len(), 1);
}
