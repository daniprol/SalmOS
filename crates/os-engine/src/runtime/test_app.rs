//! A small app for tests: a counter that returns whatever commands a test asks for.

use os_core::{
    App, AppInfo, AppState, Brain, Capability, Change, Command, Computer, EventRecord, EventStore,
    IconName, InMemoryEventStore, Job, JournalStep, LlmCall, Message, OsError, Package,
    PackageSource, Run, SystemInfo, Timer, UiNode,
};
use serde_json::{Value, json};
use std::cell::{Cell, RefCell};
use std::io::Read;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::Ordering;

use super::{GoOnline, Runtime, RuntimeConfig};
use crate::apps::{DRAWER_ID, PEOPLE_ID, drawer::Drawer, people::People};
use crate::documents::toy_format;
use crate::lua;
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
        ["add", "type", "run", "echo", "show", "document", "files_changed"]
            .map(String::from)
            .to_vec()
    }

    fn update(&mut self, msg: Message) -> Vec<Command> {
        match msg.msg_type.as_str() {
            "add" => self.model["count"] = json!(self.model["count"].as_i64().unwrap() + 1),
            // Opens a file and shows it in the widget `doc`.
            "show" => {
                self.model["shown"] = msg.payload["path"].clone();
                self.model["spelling"] = msg.payload["spelling"].clone();
                self.model["look"] = msg.payload["look"].clone();
                let path = msg.text("path").unwrap_or_default().into();
                return vec![Command::OpenDocument { path }];
            }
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
        let mut children = vec![UiNode::text(count, Default::default())];
        children.extend(
            self.source.iter().chain(&self.patches).map(|json| serde_json::from_str(json).unwrap()),
        );
        if let Some(path) = self.model["shown"].as_str() {
            let look = match path.rsplit('.').next() {
                Some("csv") => "table",
                Some("toy") => "page",
                _ => self.model["look"].as_str().unwrap_or("code"),
            };
            let document = json!({ "type": "document", "id": "doc", "path": path, "look": look,
                "spelling": self.model["spelling"] });
            children.push(serde_json::from_value(document).unwrap());
        }
        if self.id == super::BAR_ID {
            children = vec![UiNode::Row { gives: Default::default(), gap: None, children }];
        }
        UiNode::Window {
            menus: Vec::new(),
            takes: Vec::new(),
            id: String::new(),
            title: "Test".into(),
            x: 0,
            y: 0,
            w: 200,
            h: 100,
            modal: self.id == "dialog",
            flush: false,
            children,
        }
    }

    fn apply_lua_patch(&mut self, lua_code: &str) -> Result<(), OsError> {
        serde_json::from_str::<UiNode>(lua_code)?;
        self.patches.push(lua_code.into());
        Ok(())
    }

    fn snapshot(&self) -> AppState {
        let model = if self.id == LETTERS { json!({}) } else { self.model.clone() };
        AppState { model, patches: self.patches.clone() }
    }

    fn restore(&mut self, state: &AppState) -> Result<(), OsError> {
        for (name, value) in state.model.as_object().into_iter().flatten() {
            self.model[name] = value.clone();
        }
        self.patches = state.patches.clone();
        Ok(())
    }

    fn capabilities(&self) -> Vec<Capability> {
        self.capabilities.clone()
    }

    fn services(&self) -> Vec<String> {
        let tools = ["github.list_issues", "github.add_issue_comment", "github.get_me"];
        if self.id == "one" { tools.map(String::from).to_vec() } else { Vec::new() }
    }

    fn is_private(&self) -> bool {
        self.id == LETTERS
    }

    /// Answers with the names and texts of the files, or waits until nobody wants the answer.
    fn computer(&self) -> Option<Computer> {
        let compute = |mut job: Job| {
            while job.input == "wait" && !job.is_over.load(Ordering::Relaxed) {
                std::thread::yield_now();
            }
            let mut texts = Vec::new();
            for (name, file) in &mut job.files {
                let mut text = String::new();
                file.read_to_string(&mut text).unwrap();
                texts.push(json!([name, text]));
            }
            Ok(json!(texts))
        };
        (self.id != "two").then(|| Arc::new(compute) as Computer)
    }

    /// It keeps its number only.
    fn keeps(&self) -> Value {
        if self.id == LETTERS {
            json!({ "count": self.model["count"] })
        } else {
            self.model.clone()
        }
    }

    fn view_for_agent(&self) -> UiNode {
        if self.id == LETTERS { UiNode::window("Letters", Vec::new()) } else { self.view() }
    }

    fn news(&self) -> usize {
        if self.id == LETTERS { self.model["count"].as_u64().unwrap() as usize } else { 0 }
    }

    fn observe(&mut self, system: &SystemInfo) {
        self.system = system.clone();
    }
}

/// A private app.
pub const LETTERS: &str = "letters";

/// A text editor in Lua. `trash` deletes the file `a.txt`.
pub const PAD: &str = r#"
app = { title = "Pad", capabilities = { "fs_delete", "ask_agent" } }
function init() return { body = "" } end
function update(m, msg)
  if msg.type == "body" then m.body = msg.value end
  if msg.type == "clear" then m.body = "" end
  if msg.type == "trash" then return m, { cmd.delete("a.txt") } end
  if msg.type == "help" then return m, { cmd.ask("help me") } end
  return m
end
function view(m)
  return Window("Pad", {
    Input { id = "body", value = m.body, rows = 4 },
    Button { id = "clear", label = "Clear" },
    Button { id = "trash", label = "Trash" },
    Button { id = "help", label = "Help" },
  })
end"#;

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
    /// Has the apps `one` and `two` with all capabilities, `one` also with three tools of GitHub, `weak` with none, a `dialog`, the private
    /// `letters`, and a taskbar.
    pub fn new() -> Self {
        Self::with_store(Box::new(InMemoryEventStore::default()))
    }

    pub fn with_store(store: Box<dyn EventStore>) -> Self {
        Self::with_brain(store, None)
    }

    /// Also has the Lua app `pad`.
    pub fn with_brain(store: Box<dyn EventStore>, brain: Option<Box<dyn Brain>>) -> Self {
        Self::start(store, brain, true, None)
    }

    /// Also has a way to other people, and the app for it.
    pub fn online(
        store: Box<dyn EventStore>,
        brain: Option<Box<dyn Brain>>,
        way: GoOnline,
    ) -> Self {
        Self::start(store, brain, true, Some(way))
    }

    /// As if the file of `pad` were broken.
    pub fn without_pad(store: Box<dyn EventStore>) -> Self {
        Self::start(store, None, false, None)
    }

    fn start(
        store: Box<dyn EventStore>,
        brain: Option<Box<dyn Brain>>,
        has_pad: bool,
        online: Option<GoOnline>,
    ) -> Self {
        let folder = tempfile::tempdir().unwrap();
        let now = Rc::new(Cell::new(1_000_000));
        let clock = now.clone();
        let mut registry = Registry::new();
        let mut add = |id: &'static str, capabilities: &'static [Capability], hidden| {
            let info = AppInfo {
                id: id.into(),
                title: id.into(),
                icon: IconName::File,
                has_card: false,
                tells: Default::default(),
                parts: Default::default(),
            };
            let factory =
                move || Ok(Box::new(TestApp::new(id, capabilities.to_vec())) as Box<dyn App>);
            registry.add(info, Box::new(factory), hidden);
        };
        add("one", &ALL, false);
        add("two", &ALL, false);
        add("weak", &[], false);
        add("dialog", &[], true);
        add(LETTERS, &[], true);
        // A new workspace opens it.
        add("talk", &[], true);
        add(super::BAR_ID, &ALL, true);
        let info = AppInfo {
            id: "pad".into(),
            title: "Pad".into(),
            icon: IconName::Notes,
            has_card: false,
            tells: Default::default(),
            parts: Default::default(),
        };
        if has_pad {
            registry.add(info, Box::new(|| Ok(Box::new(lua::load("pad", PAD)?))), true);
        }
        if online.is_some() {
            let title = "People".into();
            let info = AppInfo {
                id: PEOPLE_ID.into(),
                title,
                icon: IconName::Users,
                has_card: false,
                tells: Default::default(),
                parts: Default::default(),
            };
            registry.add(info, Box::new(|| Ok(Box::new(People::default()))), false);
            let info = AppInfo {
                id: DRAWER_ID.into(),
                title: "Drawer".into(),
                icon: IconName::Apps,
                has_card: false,
                tells: Default::default(),
                parts: Default::default(),
            };
            registry.add(info, Box::new(|| Ok(Box::new(Drawer::default()))), false);
        }
        let os = Runtime::new(RuntimeConfig {
            workspace: folder.path().join("home"),
            // JSON makes a TestApp, everything else is Lua.
            from_source: |id, source| {
                if !source.starts_with('{') {
                    return Ok(Box::new(lua::load(id, source)?));
                }
                let mut app = TestApp::new(id, ALL.to_vec());
                app.source.push(source.into());
                Ok(Box::new(app))
            },
            themes: [
                ("upstream", "River"),
                ("shadcn", "Clean"),
                ("salmon", "Salmon"),
                ("win95", "95"),
            ]
            .map(|(id, name)| (id.into(), name.into()))
            .to_vec(),
            clock: Box::new(move || clock.get()),
            brain,
            online,
            formats: vec![toy_format()],
            ..RuntimeConfig::bare(folder.path(), store, registry)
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
        match self.os.desktop().questions.into_iter().next()? {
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

/// A store that outlives the runtime, like a database file.
#[derive(Clone, Default)]
pub struct SharedStore(Rc<RefCell<InMemoryEventStore>>);

impl SharedStore {
    /// Everything that is in it, as text.
    pub fn stored(&self) -> String {
        format!("{:?}", self.0.borrow())
    }
}

impl EventStore for SharedStore {
    fn append(&mut self, at_ms: u64, message: &Message) -> Result<EventRecord, OsError> {
        self.0.borrow_mut().append(at_ms, message)
    }
    fn events_since(&self, seq: u64) -> Result<Vec<EventRecord>, OsError> {
        self.0.borrow().events_since(seq)
    }
    fn keep_events(&mut self, count: usize) -> Result<(), OsError> {
        self.0.borrow_mut().keep_events(count)
    }
    fn push_change(&mut self, change: &Change) -> Result<(), OsError> {
        self.0.borrow_mut().push_change(change)
    }
    fn truncate_changes(&mut self, len: usize) -> Result<(), OsError> {
        self.0.borrow_mut().truncate_changes(len)
    }
    fn drop_oldest_changes(&mut self, count: usize) -> Result<(), OsError> {
        self.0.borrow_mut().drop_oldest_changes(count)
    }
    fn changes(&self) -> Result<Vec<Change>, OsError> {
        self.0.borrow().changes()
    }
    fn put_step(&mut self, step: &JournalStep) -> Result<(), OsError> {
        self.0.borrow_mut().put_step(step)
    }
    fn steps(&self, task_id: &str) -> Result<Vec<JournalStep>, OsError> {
        self.0.borrow().steps(task_id)
    }
    fn unfinished_steps(&self) -> Result<Vec<JournalStep>, OsError> {
        self.0.borrow().unfinished_steps()
    }
    fn put_run(&mut self, run: &Run) -> Result<(), OsError> {
        self.0.borrow_mut().put_run(run)
    }
    fn runs(&self) -> Result<Vec<Run>, OsError> {
        self.0.borrow().runs()
    }
    fn remove_run(&mut self, id: &str) -> Result<(), OsError> {
        self.0.borrow_mut().remove_run(id)
    }
    fn add_timer(&mut self, due_ms: u64, message: &Message) -> Result<Timer, OsError> {
        self.0.borrow_mut().add_timer(due_ms, message)
    }
    fn take_due_timers(&mut self, now_ms: u64, max: usize) -> Result<Vec<Timer>, OsError> {
        self.0.borrow_mut().take_due_timers(now_ms, max)
    }
    fn next_timer_ms(&self) -> Result<Option<u64>, OsError> {
        self.0.borrow().next_timer_ms()
    }
    fn timers_of(&self, window_id: &str) -> Result<Vec<Timer>, OsError> {
        self.0.borrow().timers_of(window_id)
    }
    fn remove_timers_of(&mut self, window_id: &str) -> Result<(), OsError> {
        self.0.borrow_mut().remove_timers_of(window_id)
    }
    fn add_llm_call(&mut self, call: &LlmCall) -> Result<(), OsError> {
        self.0.borrow_mut().add_llm_call(call)
    }
    fn llm_calls_since(&self, at_ms: u64) -> Result<Vec<LlmCall>, OsError> {
        self.0.borrow().llm_calls_since(at_ms)
    }
    fn set_value(&mut self, key: &str, value: &Value) -> Result<(), OsError> {
        self.0.borrow_mut().set_value(key, value)
    }
    fn value(&self, key: &str) -> Result<Option<Value>, OsError> {
        self.0.borrow().value(key)
    }
}

/// What `os.import_app` gets for the plain Lua file `<name>.lua`.
pub fn lua_file(name: &str, code: &str) -> Value {
    shared(name, code, &PackageSource::File { path: format!("{name}.lua") })
}

/// The same for a file from somewhere else.
pub fn shared(name: &str, code: &str, source: &PackageSource) -> Value {
    json!({ "package": Package::of_file(name, code).unwrap(), "source": source })
}
