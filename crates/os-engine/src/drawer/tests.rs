//! The drawer from the outside, with apps that an agent made.

mod memory;
mod moved;
mod one_memory;
mod packages;
mod parts;
mod places;
mod shared;
mod sites;

use os_core::{Actor, OsError, Package, SystemInfo};
use serde_json::{Value, json};

use crate::harness::agent;
use crate::runtime::test_app::{TestDesk, lua_file};

const TIMER: &str = r#"
app = { title = "Egg timer", icon = "clock", capabilities = { "fs_write", "shell" } }
function init() return { left = 3 } end
function update(m, msg)
  if msg.type == "less" then m.left = m.left - 1 end
  if msg.type == "run" then return m, { cmd.shell("ls") } end
  return m
end
function view(m) return Window("Egg timer", { Text(m.left), Button("less", "Less"), Button("run", "Run") }) end
"#;
/// Replaces a function of the app, and needs a `local` of its own.
const PATCH: &str = r#"local old = view
function view(m) local w = old(m); w.title = "Tea timer"; return w end"#;

impl TestDesk {
    fn made_by_agent(&mut self) -> String {
        self.os.open_app_from_source(agent(), "Egg Timer", TIMER).unwrap()
    }

    fn info(&mut self) -> SystemInfo {
        self.os.system_info()
    }

    fn saved(&mut self) -> Vec<(String, String)> {
        let apps = self.info().saved_apps.into_iter();
        apps.map(|app| (app.info.id, app.tags.join("+"))).collect()
    }

    fn drawer_file(&self, name: &str) -> Option<String> {
        std::fs::read_to_string(self.folder.path().join("drawer").join(name)).ok()
    }

    fn refuses(&mut self, actor: Actor, msg_type: &str, payload: Value) -> OsError {
        self.send(actor, "desktop", msg_type, payload).unwrap_err()
    }
}

fn saved(apps: &[(&str, &str)]) -> Vec<(String, String)> {
    apps.iter().map(|(id, tags)| (id.to_string(), tags.to_string())).collect()
}

#[test]
fn an_app_of_the_agent_is_kept_and_opens_again_as_code_of_an_agent() {
    let mut desk = TestDesk::new();
    let window = desk.made_by_agent();
    assert!(desk.info().windows[0].unsaved);
    desk.person(&window, "os.save_app", json!({}));
    assert_eq!(desk.saved(), saved(&[("egg-timer", "")]));
    assert!(!desk.info().windows[0].unsaved);
    assert_eq!(desk.drawer_file("egg-timer.lua").as_deref(), Some(TIMER));

    desk.person(&window, "os.close", json!({}));
    desk.open("egg-timer");
    // The person's own click runs nothing without a question.
    desk.person("egg-timer-2", "run", json!({}));
    let (_, actor, action) = desk.question().unwrap();
    assert_eq!(actor, "agent:egg-timer-2");
    assert!(action.contains("run a shell command"), "{action}");
}

#[test]
fn what_was_changed_in_the_app_is_saved_too_and_replaces_the_old_one() {
    let mut desk = TestDesk::new();
    let window = desk.made_by_agent();
    desk.person(&window, "os.save_app", json!({}));
    desk.person("desktop", "os.tag_app", json!({ "app": "egg-timer", "tags": "kitchen" }));
    for title in ["Tea", "Soup"] {
        desk.os.patch_app(agent(), &window, &PATCH.replace("Tea", title)).unwrap();
        assert!(desk.info().windows[0].unsaved);
        desk.person(&window, "os.save_app", json!({}));
        assert_eq!(desk.saved(), saved(&[("egg-timer", "kitchen")]), "still one app");
    }
    desk.open("egg-timer");
    assert!(format!("{:?}", desk.window("egg-timer")).contains("Soup timer"));
}

#[test]
fn every_change_of_the_drawer_can_be_undone() {
    let mut desk = TestDesk::new();
    let window = desk.made_by_agent();
    desk.person(&window, "os.save_app", json!({}));
    desk.person("desktop", "os.tag_app", json!({ "app": "egg-timer", "tags": "a, b" }));
    desk.person("desktop", "os.remove_app", json!({ "app": "egg-timer" }));
    assert_eq!(desk.saved(), []);
    for expected in [&[("egg-timer", "a+b")][..], &[("egg-timer", "")], &[]] {
        desk.person("desktop", "os.undo", json!({}));
        assert_eq!(desk.saved(), saved(expected));
    }
    assert_eq!(desk.drawer_file("egg-timer.lua"), None);
    desk.person("desktop", "os.redo", json!({}));
    assert_eq!(desk.saved(), saved(&[("egg-timer", "")]));
}

#[test]
fn an_exported_app_can_be_imported_with_its_tags() {
    let mut desk = TestDesk::new();
    desk.open("one");
    let window = desk.made_by_agent();
    desk.person(&window, "os.save_app", json!({}));
    desk.person("desktop", "os.tag_app", json!({ "app": "egg-timer", "tags": "kitchen" }));
    desk.person("one", "os.export_app", json!({ "app": "egg-timer" }));
    let text = desk.read("apps/egg-timer.salmos").unwrap();
    let package = Package::read(&text).unwrap();
    assert_eq!((package.code(), &package.version[..]), (Some(TIMER), "1.0"));
    assert_eq!(
        (package.may.words(), &package.data),
        (vec!["fs_write".into(), "shell".into()], &None)
    );
    assert_eq!(desk.result("one").0, "file_written");

    let import = |id: &str| {
        let package = Package { id: id.into(), ..package.clone() };
        json!({ "package": package, "source": { "from": "file", "path": "got/x.salmos" } })
    };
    let error = desk.refuses(Actor::Human, "os.import_app", import("again"));
    assert!(error.to_string().contains("already, as `egg-timer`"), "{error}");
    desk.person("desktop", "os.remove_app", json!({ "app": "egg-timer" }));
    // `one` and `desktop` are taken.
    desk.person("desktop", "os.import_app", import("one"));
    assert_eq!(desk.saved(), saved(&[("one-2", "kitchen")]));
}

#[test]
fn only_the_person_here_changes_the_drawer_and_only_apps_get_in() {
    let mut desk = TestDesk::new();
    let window = desk.made_by_agent();
    for actor in [agent(), Actor::Remote("ana".into())] {
        assert!(matches!(
            desk.send(actor, &window, "os.save_app", json!({})),
            Err(OsError::Denied(_))
        ));
    }
    desk.open("one");
    assert!(desk.send(Actor::Human, "one", "os.save_app", json!({})).is_err());
    for source in ["function (", "app = {}", "os.exit()"] {
        desk.refuses(Actor::Human, "os.import_app", lua_file("x", source));
    }
    assert_eq!(desk.saved(), []);
    assert!(!desk.folder.path().join("drawer").exists());
}

#[test]
fn an_agent_can_open_a_saved_app_and_undo_closes_it() {
    let mut desk = TestDesk::new();
    let window = desk.made_by_agent();
    desk.person(&window, "os.save_app", json!({}));
    desk.person(&window, "os.close", json!({}));
    desk.send(agent(), "desktop", "os.open", json!({ "app": "egg-timer" })).unwrap();
    assert_eq!(desk.info().windows.len(), 1);
    desk.person("desktop", "os.undo", json!({}));
    assert_eq!(desk.info().windows, []);
}

/// A name as long as a name can be, and two apps that both want it.
#[test]
fn every_saved_app_is_there_after_a_restart_and_none_is_written_over() {
    let mut desk = TestDesk::new();
    let names = ["abcdefghijklmnopqrstuvwxyz-abcdefghijkl-end", &"a".repeat(60), &"a".repeat(50)];
    for (number, name) in names.iter().enumerate() {
        let source = format!("{TIMER}-- {number}");
        desk.person("desktop", "os.import_app", lua_file(name, &source));
    }
    let before = desk.saved();
    assert_eq!(before.len(), 3);
    let from_source = |id: &str, code: &str| Ok(Box::new(crate::lua::load(id, code)?) as _);
    let next_start = super::Shelf::open(desk.folder.path().join("drawer"), from_source);
    let ids: Vec<&str> = next_start.apps().map(|app| app.info.id.as_str()).collect();
    assert_eq!(ids, before.iter().map(|(id, _)| id.as_str()).collect::<Vec<_>>());

    // A file that nobody can read as an app is still somebody's file.
    std::fs::write(desk.folder.path().join("drawer/odd.lua"), [0xff]).unwrap();
    desk.person("desktop", "os.import_app", lua_file("odd", TIMER));
    assert!(desk.saved().iter().any(|(id, _)| id == "odd-2"));
    // Somebody else removed the file already.
    std::fs::remove_file(desk.folder.path().join("drawer/odd-2.lua")).unwrap();
    desk.person("desktop", "os.remove_app", json!({ "app": "odd-2" }));
    assert_eq!(desk.saved(), before);
}

#[test]
fn a_patch_adds_no_capabilities_by_being_saved() {
    let mut desk = TestDesk::new();
    let before = ["fs_write", "shell"];
    let window = desk.made_by_agent();
    let more = "app.capabilities = { 'fs_read', 'fs_delete', 'desktop' }";
    desk.os.patch_app(agent(), &window, more).unwrap();
    desk.person(&window, "os.save_app", json!({}));
    assert_eq!(json!(desk.info().saved_apps[0].may.capabilities), json!(before));

    let trick = format!("{more}; app = setmetatable({{}}, {{ __index = app, __newindex = init }})");
    if desk.os.patch_app(agent(), &window, &trick).is_ok() {
        let _ = desk.send(Actor::Human, &window, "os.save_app", json!({}));
    }
    assert_eq!(json!(desk.info().saved_apps[0].may.capabilities), json!(before));
}

#[test]
fn tags_are_the_persons_and_not_the_agents() {
    let mut desk = TestDesk::new();
    let source = format!("-- tags: bank, safe\n{TIMER}");
    let window = desk.os.open_app_from_source(agent(), "egg", &source).unwrap();
    desk.person(&window, "os.save_app", json!({}));
    desk.person(&window, "os.save_app", json!({}));
    assert_eq!(desk.saved(), saved(&[("egg", "")]));
    assert!(!desk.info().windows[0].unsaved);
}
