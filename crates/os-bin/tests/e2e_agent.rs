//! The agent on the real desktop: the real apps and the real database, with a scripted brain
//! and a clock that stands still. The files in `haiku/` are real answers of Claude Haiku,
//! recorded with `--brain stdio --record-brain`.

use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use os_adapters::store_sqlite::SqliteEventStore;
use os_core::agent::FsOp;
use os_core::{Actor, Brain, Idea, IdeasState, Message, ToolCall, UiNode};
use os_engine::harness::brains::Seen;
use os_engine::harness::{MockBrain, ReplayBrain, prompt};
use os_engine::registry::Registry;
use os_engine::runtime::{Runtime, RuntimeConfig};
use os_engine::{apps, lua};
use serde_json::{Value, json};
use tempfile::TempDir;

const PATIENCE: Duration = Duration::from_secs(30);
/// The Notes that most recordings of Haiku are about. `apps_2` has the one after it.
const OLD_APPS: &str = "tests/haiku/apps";

const ADD_SHOUT: &str = "local old_view, old_update = view, update
function view(m)
  local window = old_view(m)
  table.insert(window.children, Button { id = 'shout', label = 'Shout' })
  return window
end
function update(m, msg)
  if msg.type == 'shout' then
    m.body = m.body:upper()
    return m
  end
  return old_update(m, msg)
end";

struct Desk {
    os: Runtime,
    folder: TempDir,
}

impl Desk {
    fn new(brain: impl Brain + 'static) -> Self {
        Desk::with_apps("../../apps", brain)
    }

    /// `apps` is a folder, seen from this crate.
    fn with_apps(apps: &str, brain: impl Brain + 'static) -> Self {
        let folder = tempfile::tempdir().unwrap();
        let mut registry = Registry::new();
        let apps_folder = Path::new(env!("CARGO_MANIFEST_DIR")).join(apps);
        let (lua_apps, problems) = lua::find_apps(&apps_folder);
        assert_eq!(problems, []);
        lua_apps.into_iter().for_each(|(info, make)| registry.add(info, make, false));
        apps::add_built_in(&mut registry);

        let store = Box::new(SqliteEventStore::open(&folder.path().join("salmos.db")).unwrap());
        let os = Runtime::new(RuntimeConfig {
            themes: vec![("salmon".into(), "Salmon".into())],
            clock: Box::new(|| 1_000_000),
            brain: Some(Box::new(brain)),
            ..RuntimeConfig::bare(folder.path(), store, registry)
        })
        .unwrap();
        Desk { os, folder }
    }

    /// Haiku answers again what it answered in a live session. `apps` are the ones of that time.
    fn with_haiku(apps: &str, recording: &str) -> Self {
        let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/haiku");
        Desk::with_apps(apps, ReplayBrain::from_file(&folder.join(recording)).unwrap())
    }

    /// The person does something, and everything that follows from it happens.
    fn person(&mut self, window_id: &str, msg_type: &str, payload: Value) {
        self.os.dispatch(Message::new(Actor::Human, window_id, msg_type, payload)).unwrap();
        self.settle();
    }

    fn settle(&mut self) {
        assert!(self.os.run_until_idle(PATIENCE), "a job takes too long");
    }

    fn open(&mut self, app: &str) {
        self.person("desktop", "os.open", json!({ "app": app }));
    }

    /// A widget of the front window.
    fn widget(&mut self, id: &str) -> Option<UiNode> {
        self.os.desktop().windows.last().and_then(|window| window.find(id)).cloned()
    }

    /// The person asks for ideas and takes the first one.
    fn first_idea(&mut self, window_id: &str) -> String {
        self.person(window_id, "os.suggest", json!({}));
        let IdeasState::Found(mut ideas) = self.os.desktop().agent.ideas.unwrap().state else {
            panic!("no ideas")
        };
        self.person(window_id, "os.accept_idea", json!({ "index": 0 }));
        ideas.remove(0).label
    }

    /// The error of the front window.
    fn has_error(&mut self) -> bool {
        self.widget("os.dismiss_error").is_some()
    }

    fn texts(&mut self) -> String {
        format!("{:?}", self.os.desktop().windows.last())
    }

    fn body(&self) -> Value {
        self.os.app("notes").unwrap().state_json()["body"].clone()
    }
}

#[test]
fn an_idea_leads_to_a_new_button_that_works_until_it_is_undone() {
    let idea = Idea {
        label: "Add a shout button".into(),
        msg_type: "os.ask".into(),
        payload: json!({ "prompt": "add a shout button" }),
    };
    let patch = ToolCall::PatchWindow {
        window_id: "notes".into(),
        lua: ADD_SHOUT.into(),
        new_window: false,
        old: String::new(),
    };
    let mut desk = Desk::new(MockBrain::new(vec![vec![patch]]).with_ideas(vec![vec![idea]]));
    desk.open("notes");
    desk.person("notes", "body", json!({ "value": "fresh salmon" }));
    assert_eq!(desk.first_idea("notes"), "Add a shout button");
    assert!(desk.widget("shout").is_some());
    assert_eq!(desk.body(), "fresh salmon", "a patch keeps what the person wrote");
    desk.person("notes", "shout", json!({}));
    assert_eq!(desk.body(), "FRESH SALMON");

    desk.person("desktop", "os.undo", json!({}));
    assert_eq!(desk.body(), "fresh salmon");
    desk.person("desktop", "os.undo", json!({}));
    assert_eq!(desk.widget("shout"), None);
    assert_eq!(desk.body(), "fresh salmon");
}

#[test]
fn an_agent_deletes_a_file_only_with_permission_and_undo_brings_it_back() {
    let path = "plans.txt".to_string();
    let delete = ToolCall::FsOps {
        op: FsOp::Delete,
        path,
        content: String::new(),
        old: String::new(),
        lines: None,
        to: String::new(),
        words: String::new(),
        page: None,
    };
    let mut desk = Desk::new(MockBrain::new(vec![vec![delete.clone()], vec![], vec![delete]]));
    let file = desk.folder.path().join("workspace/plans.txt");
    std::fs::write(&file, "world domination").unwrap();

    desk.person("desktop", "os.ask", json!({ "prompt": "delete my plans" }));
    let id = desk.os.desktop().questions.remove(0).id().unwrap().to_string();
    assert!(file.exists(), "nobody agreed yet");
    desk.person("desktop", "os.permit", json!({ "arg": id }));
    assert!(!file.exists());
    desk.person("desktop", "os.undo", json!({}));
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "world domination");

    desk.person("desktop", "os.ask", json!({ "prompt": "delete my plans" }));
    let id = desk.os.desktop().questions.remove(0).id().unwrap().to_string();
    desk.person("desktop", "os.deny", json!({ "arg": id }));
    assert!(file.exists());
}

#[test]
fn a_failed_command_offers_a_fix_that_wakes_the_brain() {
    let brain = MockBrain::default();
    let seen: Arc<Mutex<Seen>> = brain.seen();
    let mut desk = Desk::new(brain);
    desk.open("terminal");
    desk.person("terminal", "line", json!({ "value": "cat nothing.txt", "submit": true }));
    assert!(matches!(desk.widget("line"), Some(UiNode::Terminal { fix: true, .. })));

    desk.person("terminal", "os.fix", json!({}));
    let seen = seen.lock().unwrap();
    assert!(seen.requests[0].input.as_ref().unwrap().contains("nothing.txt"));
    assert_eq!(seen.requests[0].window_id, "terminal");
    assert!(prompt::render_request(&seen.requests[0]).contains("cat nothing.txt"));
}

#[test]
fn haiku_adds_a_button_that_sorts() {
    let mut desk = Desk::with_haiku("tests/haiku/apps_2", "sort_button.jsonl");
    desk.open("notes");
    desk.person("notes", "body", json!({ "value": "pears\nmilk\nApples" }));
    desk.person("notes", "os.ask", json!({ "prompt": "add a button that sorts the lines" }));
    desk.person("notes", "sort", json!({}));
    assert_eq!(desk.body(), "Apples\nmilk\npears");
    desk.person("desktop", "os.undo", json!({}));
    assert_eq!(desk.body(), "pears\nmilk\nApples");
}

#[test]
fn one_answer_is_enough_for_five_tasks_but_not_for_the_next_request() {
    let mut desk = Desk::with_haiku("../../apps", "shopping_to_todo.jsonl");
    desk.open("notes");
    let answer = |desk: &mut Desk, always: bool| {
        let question = desk.os.desktop().questions.remove(0);
        assert!(format!("{question:?}").contains("wants to overwrite todo.txt"));
        let id = question.id().unwrap();
        desk.person("desktop", "os.permit", json!({ "arg": id, "always": always }));
        assert_eq!(desk.os.desktop().questions, []);
    };
    let tasks = |desk: &Desk| {
        let list = std::fs::read_to_string(desk.folder.path().join("workspace/todo.txt"));
        list.unwrap().lines().count()
    };
    desk.person("notes", "os.ask", json!({ "prompt": "add what I need to buy to my list" }));
    answer(&mut desk, true);
    assert_eq!(tasks(&desk), 5);
    desk.person("todo", "os.ask", json!({ "prompt": "add batteries too" }));
    answer(&mut desk, false);
    assert_eq!(tasks(&desk), 6);
}

#[test]
fn haiku_splits_the_costs_as_it_suggested() {
    let mut desk = Desk::with_haiku(OLD_APPS, "split_costs.jsonl");
    desk.open("notes");
    desk.person("notes", "new", json!({}));
    let costs = "Boat rental 240\nFuel 65.50\nFood 82.30\nHarbour fee 18\nSplit between 4 people";
    desk.person("notes", "body", json!({ "value": costs }));
    assert_eq!(desk.first_idea("notes"), "Work out the split");
    assert!(desk.texts().contains("Total 405.80, each of 4: 101.45"));
    desk.person("notes", "body", json!({ "value": costs.replace("65.50", "95.50") }));
    assert!(desk.texts().contains("Total 435.80"), "it goes on counting");
}

#[test]
fn haiku_accepts_a_no() {
    let mut desk = Desk::with_haiku(OLD_APPS, "refused_delete.jsonl");
    let notes = desk.folder.path().join("workspace/notes");
    std::fs::create_dir_all(&notes).unwrap();
    for name in ["Boat trip", "Harbour", "Shopping", "Welcome"] {
        std::fs::write(notes.join(format!("{name}.txt")), "text").unwrap();
    }
    desk.open("files");
    desk.person("files", "os.ask", json!({ "prompt": "delete the welcome note" }));
    let question = desk.os.desktop().questions.remove(0);
    assert!(format!("{question:?}").contains("wants to delete notes/Welcome.txt"));
    desk.person("desktop", "os.deny", json!({ "arg": question.id().unwrap() }));
    assert!(notes.join("Welcome.txt").exists());
    assert_eq!(desk.os.desktop().questions, [], "it doesn't ask again");
    assert!(!desk.has_error());
}

#[test]
fn an_app_with_a_mistake_never_opens() {
    let mut desk = Desk::with_haiku(OLD_APPS, "mood_calendar.jsonl");
    desk.person("desktop", "os.ask", json!({ "prompt": "make a mood calendar" }));
    assert!(desk.os.app("mood").is_none(), "its list with gaps is found in the copy");
}

/// Such an app opened when nothing was tried first, and some mistakes still need a person to be seen.
#[test]
fn haiku_repairs_the_app_that_it_wrote() {
    let recording = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/haiku/mood_calendar.jsonl");
    let recording = std::fs::read_to_string(recording).unwrap();
    // It wrote the app and said so. The rest is the repair.
    let answers: Vec<_> = recording.lines().filter(|line| !line.is_empty()).collect();
    let first: Value = serde_json::from_str(answers[0]).unwrap();
    let folder = tempfile::tempdir().unwrap();
    let code = first["response"][0]["lua"].as_str().unwrap();
    std::fs::write(folder.path().join("mood.lua"), code).unwrap();
    std::fs::write(folder.path().join("repair.jsonl"), answers[2..].join("\n")).unwrap();
    let brain = ReplayBrain::from_file(&folder.path().join("repair.jsonl")).unwrap();
    let mut desk = Desk::with_apps(folder.path().to_str().unwrap(), brain);

    desk.open("mood");
    desk.person("mood", "set_bad", json!({}));
    assert!(desk.has_error(), "its first version has a list with gaps");
    desk.person("mood", "os.fix", json!({}));
    desk.person("mood", "day", json!({ "value": 3 }));
    desk.person("mood", "set_bad", json!({}));
    assert!(!desk.has_error());
    let days = desk.os.app("mood").unwrap().state_json()["days"].clone();
    assert_eq!(days, json!({ "3": "bad", "25": "great" }), "it tried its repair with today");
}
