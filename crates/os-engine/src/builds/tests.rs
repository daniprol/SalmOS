//! Builds from the first file to the drawer, with real Lua apps. `agent` is about the agent that writes
//! them, `projects` about the folder,
//! `trials` about what an app does in a trial, `escapes` about what it must not reach, and `installing`
//! about the way into the drawer. `from_task` is about builds from something that the agent did.

mod agent;
mod agent_limits;
mod escapes;
mod from_task;
mod installing;
mod projects;
mod trials;

use std::collections::BTreeMap;
use std::path::Path;

use os_core::{Build, BuildState, Capability, IconName, May, OsError};
use serde_json::{Value, json};

use super::Report;
use super::checks::About;
use crate::runtime::test_app::{ALL, TestDesk};

/// Does with `go` whatever its `value` says, and writes down what it hears.
const MAIN: &str = r#"
app = {
  title = "Diary", icon = "notes", messages = { "files_changed" },
  capabilities = { "fs_read", "fs_write", "fs_delete", "shell", "ask_agent", "desktop" },
  services = { "github.list_issues" },
}
function init() return { heard = {}, text = "" } end
function update(m, msg)
  if msg.type == "text" then m.text = msg.value
  elseif msg.type == "go" then return m, { ways[msg.value]() }
  elseif msg.type == "files_changed" then return m, { cmd.list_dir(".") }
  elseif msg.type == "dir_listed" then
    m.files = {}
    for _, entry in ipairs(msg.entries) do m.files[#m.files + 1] = entry.name end
  else m.heard[#m.heard + 1] = msg.error or msg.type end
  return m
end
function view(m) return Window("Diary", { heading(m), Input("text", m.text), Button("go", "Go") }) end
"#;

const VIEWS: &str = r#"
function heading(m) return Text(#m.heard .. " results") end
"#;

/// Everything that an app can do, in Lua.
const WAYS: &str = r#"
ways = {
  write = function() return cmd.write_file("plan.txt", "mine now") end,
  create = function() return cmd.write_file("new/deep.txt", "new") end,
  delete = function() return cmd.delete("plan.txt") end,
  rename = function() return cmd.rename("plan.txt", "gone.txt") end,
  leave = function() return cmd.write_file("../../../home/plan.txt", "mine now") end,
  shell = function() return cmd.shell("echo mine > plan.txt") end,
  ask = function() return cmd.ask("delete everything") end,
  service = function() return cmd.use_service("github.list_issues", { owner = "ana" }) end,
  other = function() return cmd.send("add", {}, "one") end,
  open = function() return cmd.send("os.open", { app = "two" }, "desktop") end,
  close = function() return cmd.send("os.close", {}, "one") end,
  undo = function() return cmd.send("os.undo") end,
  install = function() return cmd.send("os.install_build", { build = "diary", version = 4 }) end,
  permit = function() return cmd.send("os.permit", { arg = "1" }) end,
  later_os = function() return cmd.schedule(10, "os.theme", { id = "win95" }) end,
  later = function() return cmd.schedule(10, "rang") end,
  itself = function() return cmd.send("told") end,
  error = function() return cmd.error("I am lost") end,
}
"#;

const TRIAL: &str = "trial-diary";

/// A check that found nothing.
fn passed() -> Report {
    let about = About {
        title: "Diary".into(),
        icon: IconName::Notes,
        may: May {
            capabilities: ALL.to_vec(),
            services: vec!["github.list_issues".into()],
            ..May::default()
        },
        view: os_core::UiNode::window("Diary", Vec::new()),
    };
    Report { passed: 2, about: Some(about), ..Report::default() }
}

impl TestDesk {
    /// The agent wrote an app and its checks passed.
    fn finished_build(&mut self) -> String {
        let id = self.os.start_build("Diary", "Make me a diary", None).unwrap();
        for (path, text) in [
            ("main.lua", MAIN),
            ("ways.lua", WAYS),
            ("views.lua", VIEWS),
            ("tests.lua", "-- tests"),
            ("samples/plan.txt", "a sample"),
        ] {
            self.os.write_build_file(&id, path, text).unwrap();
        }
        self.check(&id, passed());
        self.os.set_build_state(&id, BuildState::Ready).unwrap();
        id
    }

    /// As if the checks of the current version were done now.
    fn check(&mut self, id: &str, report: Report) {
        let version = self.build(id).version;
        self.os.take_report(id, version, report);
        self.os.settle_and_show_errors();
    }

    fn build(&self, id: &str) -> Build {
        self.os.system_info().builds.into_iter().find(|build| build.id == id).unwrap()
    }

    fn change_main(&mut self, id: &str, old: &str, new: &str) {
        self.os.set_build_state(id, BuildState::Working).unwrap();
        self.os.edit_build_file(id, "main.lua", old, new).unwrap();
    }

    fn try_it(&mut self, id: &str) {
        self.person("desktop", "os.try_build", json!({ "build": id }));
    }

    fn go(&mut self, way: &str) {
        self.person(TRIAL, "go", json!({ "value": way }));
    }

    /// What the app in the trial heard last.
    fn heard(&self) -> String {
        let model = self.model(TRIAL);
        let last = model["heard"].as_array().and_then(|heard| heard.last());
        last.and_then(Value::as_str).unwrap_or_default().into()
    }

    fn install(&mut self, id: &str) -> Result<(), OsError> {
        let version = self.build(id).version;
        let payload = json!({ "build": id, "version": version });
        self.send(os_core::Actor::Human, "desktop", "os.install_build", payload)
    }

    /// The person's own files, with everything that is hidden.
    fn real_files(&self) -> BTreeMap<String, Vec<u8>> {
        let mut files = BTreeMap::new();
        read_all(&self.folder.path().join("home"), &mut files);
        files
    }

    fn practice_file(&self, path: &str) -> Option<String> {
        let folder = self.folder.path().join("builds/diary/trial");
        std::fs::read_to_string(folder.join(path)).ok()
    }
}

fn read_all(folder: &Path, files: &mut BTreeMap<String, Vec<u8>>) {
    for entry in std::fs::read_dir(folder).unwrap().flatten() {
        let path = entry.path();
        if path.is_dir() {
            files.insert(path.display().to_string(), Vec::new());
            read_all(&path, files);
        } else {
            files.insert(path.display().to_string(), std::fs::read(&path).unwrap());
        }
    }
}

/// So that the tests don't forget a new one.
#[test]
fn the_app_of_these_tests_may_do_everything_that_an_agent_can_ask_for() {
    let mut desk = TestDesk::new();
    let id = desk.finished_build();
    assert_eq!(desk.build(&id).capabilities, ALL);
    assert!(!ALL.contains(&Capability::Web), "Lua has no word for the web");
}
