//! A small app for tests: a counter that returns whatever commands a test asks for.

use os_core::{
    App, AppInfo, AppState, Capability, Command, IconName, InMemoryEventStore, Message, OsError,
    SystemInfo, UiNode,
};
use serde_json::{Value, json};
use std::cell::Cell;
use std::rc::Rc;

use super::{Runtime, RuntimeConfig};
use crate::registry::Registry;

/// `add` counts, `type` sets the text, `run { commands }` returns commands, `echo { to }` keeps
/// two windows talking forever. The last result that the OS sent is in `result`.
pub struct TestApp {
    id: String,
    model: Value,
    /// The JSON of the widgets below the count.
    source: Vec<String>,
    patches: Vec<String>,
    capabilities: Vec<Capability>,
    system: SystemInfo,
}

impl TestApp {
    pub fn new(id: &str, capabilities: Vec<Capability>) -> Self {
        let model = json!({ "count": 0, "text": "", "result": null });
        TestApp {
            id: id.into(),
            model,
            source: Vec::new(),
            patches: Vec::new(),
            capabilities,
            system: SystemInfo::default(),
        }
    }
}

impl App for TestApp {
    fn id(&self) -> &str {
        &self.id
    }

    fn title(&self) -> &str {
        "Test"
    }

    fn state_json(&self) -> Value {
        self.model.clone()
    }

    fn available_messages(&self) -> Vec<String> {
        ["add", "type", "run", "echo", "files_changed"].map(String::from).to_vec()
    }

    fn update(&mut self, msg: Message) -> Vec<Command> {
        match msg.msg_type.as_str() {
            "add" => self.model["count"] = json!(self.model["count"].as_i64().unwrap() + 1),
            "type" => self.model["text"] = msg.payload["value"].clone(),
            "run" => return serde_json::from_value(msg.payload["commands"].clone()).unwrap(),
            "echo" => {
                return vec![Command::Send {
                    window_id: msg.text("to").map(String::from),
                    msg_type: "echo".into(),
                    payload: json!({ "to": msg.window_id }),
                }];
            }
            "files_changed" => {}
            name => self.model["result"] = json!({ "name": name, "payload": msg.payload }),
        }
        Vec::new()
    }

    /// A patch is the JSON of one more widget to show.
    fn view(&self) -> UiNode {
        let count = format!("{} of {}", self.model["count"], self.system.windows.len());
        let mut children = vec![UiNode::Text { content: count, style: Default::default() }];
        children.extend(
            self.source.iter().chain(&self.patches).map(|json| serde_json::from_str(json).unwrap()),
        );
        if self.id == super::BAR_ID {
            children = vec![UiNode::Row { gap: None, children }];
        }
        UiNode::Window {
            id: String::new(),
            title: "Test".into(),
            x: 0,
            y: 0,
            w: 200,
            h: 100,
            modal: self.id == "dialog",
            children,
        }
    }

    fn apply_lua_patch(&mut self, lua_code: &str) -> Result<(), OsError> {
        serde_json::from_str::<UiNode>(lua_code)?;
        self.patches.push(lua_code.into());
        Ok(())
    }

    fn snapshot(&self) -> AppState {
        AppState { model: self.model.clone(), patches: self.patches.clone() }
    }

    fn restore(&mut self, state: &AppState) -> Result<(), OsError> {
        self.model = state.model.clone();
        self.patches = state.patches.clone();
        Ok(())
    }

    fn capabilities(&self) -> Vec<Capability> {
        self.capabilities.clone()
    }

    fn observe(&mut self, system: &SystemInfo) {
        self.system = system.clone();
    }
}

/// A runtime with a clock that a test can turn, in its own workspace folder.
pub struct TestDesk {
    pub os: Runtime,
    pub now: Rc<Cell<u64>>,
    pub folder: tempfile::TempDir,
}

pub const ALL: [Capability; 6] = [
    Capability::FsRead,
    Capability::FsWrite,
    Capability::FsDelete,
    Capability::Shell,
    Capability::AskAgent,
    Capability::Desktop,
];

impl TestDesk {
    /// Has the apps `one` and `two` with all capabilities, `weak` with none, a `dialog`, and a
    /// menu bar.
    pub fn new() -> Self {
        Self::with_store(Box::new(InMemoryEventStore::default()))
    }

    pub fn with_store(store: Box<dyn os_core::EventStore>) -> Self {
        let folder = tempfile::tempdir().unwrap();
        let now = Rc::new(Cell::new(1_000_000));
        let clock = now.clone();
        let mut registry = Registry::new();
        let mut add = |id: &'static str, capabilities: &'static [Capability], hidden| {
            let info = AppInfo { id: id.into(), title: id.into(), icon: IconName::File };
            let factory =
                move || Ok(Box::new(TestApp::new(id, capabilities.to_vec())) as Box<dyn App>);
            registry.add(info, Box::new(factory), hidden);
        };
        add("one", &ALL, false);
        add("two", &ALL, false);
        add("weak", &[], false);
        add("dialog", &[], true);
        add(super::BAR_ID, &ALL, true);
        let os = Runtime::new(RuntimeConfig {
            store,
            workspace: folder.path().join("home"),
            registry,
            from_source: |id, source| {
                let mut app = TestApp::new(id, ALL.to_vec());
                app.source.push(source.into());
                Ok(Box::new(app))
            },
            themes: vec![("salmon".into(), "Salmon".into()), ("win95".into(), "95".into())],
            clock: Box::new(move || clock.get()),
        })
        .unwrap();
        TestDesk { os, now, folder }
    }

    pub fn send(
        &mut self,
        actor: os_core::Actor,
        window_id: &str,
        msg_type: &str,
        payload: Value,
    ) -> Result<(), OsError> {
        self.os.dispatch(Message::new(actor, window_id, msg_type, payload))
    }

    /// The person does something that must work.
    pub fn person(&mut self, window_id: &str, msg_type: &str, payload: Value) {
        self.send(os_core::Actor::Human, window_id, msg_type, payload).unwrap();
    }

    pub fn open(&mut self, app: &str) {
        self.person("desktop", "os.open", json!({ "app": app }));
    }

    /// The person clicks a button of an app that returns `command`.
    pub fn run(&mut self, window_id: &str, command: Command) {
        self.person(window_id, "run", json!({ "commands": [command] }));
    }

    pub fn model(&self, window_id: &str) -> Value {
        self.os.app(window_id).unwrap().state_json()
    }

    /// Name and payload of the last result that a window got.
    pub fn result(&self, window_id: &str) -> (String, Value) {
        let result = &self.model(window_id)["result"];
        (result["name"].as_str().unwrap_or_default().into(), result["payload"].clone())
    }

    /// `(id, actor, action)` of the question on the screen.
    pub fn question(&mut self) -> Option<(String, String, String)> {
        match self.os.desktop().permission? {
            UiNode::Permission { id, actor, action, .. } => Some((id, actor, action)),
            _ => None,
        }
    }

    pub fn window(&mut self, id: &str) -> UiNode {
        let desktop = self.os.desktop();
        desktop.windows.into_iter().find(|window| window.id() == Some(id)).unwrap()
    }

    pub fn write(&self, path: &str, content: &str) {
        std::fs::write(self.folder.path().join("home").join(path), content).unwrap();
    }

    pub fn read(&self, path: &str) -> Option<String> {
        std::fs::read_to_string(self.folder.path().join("home").join(path)).ok()
    }
}
