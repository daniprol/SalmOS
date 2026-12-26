//! `app` in a test: what a person can do and see, and a few things that only a test needs.
//!
//! | In Lua | What it does |
//! | :-- | :-- |
//! | `app:send(id, payload)` | Uses a widget, or sends one of `app.messages` |
//! | `app:wait(ms)` | Lets time go by, so that timers go off |
//! | `app:reopen()` | Closes the window and opens a new one, with the same files |
//! | `app:shows(text)` | Whether the view has this text |
//! | `app:tree()` | The view as text |
//! | `app:file(path)` | The text of a file, or nil |
//! | `app.model` | A copy of the model as it is now |
//! | `app.error` | The error that the last `send` or `wait` led to, or nil |
//! | `app:answer_shell(command, answer)` | What a command will print |
//! | `app:answer_service(tool, answer)` | What a tool of an outside service will answer |
//! | `app:answer_agent(text)` | What the agent will say to the next question |
//!
//! An error that the person would see makes the test fail, unless the test reads `app.error`.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Instant;

use mlua::{Lua, UserData, UserDataFields, UserDataMethods, Value as LuaValue};
use os_core::{Actor, Message, UiNode};
use serde_json::{Map, Value, json};

use super::running::Running;
use super::stage::Stage;
use super::widgets::{complete, nodes, outline, shows};
use crate::lua::data::{from_lua, to_lua};
use crate::lua::error_at_call;
use crate::lua::meter::Meter;

/// How many widgets a message about a wrong name lists.
const MAX_NAMES: usize = 30;
/// How many bytes all prepared answers of a test have.
const MAX_ANSWERS: usize = 1024 * 1024;

#[derive(Clone)]
pub struct Handle {
    pub app: Rc<RefCell<Running>>,
    /// Of the sandbox of the tests. What the app does has limits of its own.
    meter: Rc<Meter>,
    error_was_read: Rc<Cell<bool>>,
}

impl Handle {
    pub fn new(app: Running, meter: Rc<Meter>) -> Handle {
        let app = Rc::new(RefCell::new(app));
        Handle { app, meter, error_was_read: Rc::new(Cell::new(false)) }
    }

    /// Opens a new window for the next test.
    pub fn restart(&self, stage: &Stage, ends: Instant) -> Result<(), String> {
        self.error_was_read.set(false);
        let mut app = self.app.borrow_mut();
        app.reload()?;
        app.restart(stage, true, ends)
    }

    /// Fails when the app showed an error that the test did not look at.
    pub fn check_error(&self) -> Result<(), String> {
        let app = self.app.borrow();
        match app.troubles.last() {
            Some(trouble) if !self.error_was_read.get() => Err(format!(
                "the app shows an error: {}. A test that expects it reads `app.error`",
                app.words_for(trouble)
            )),
            _ => Ok(()),
        }
    }

    /// Lets the app do something. It counts as its own time, and errors get the line of the test.
    fn act(
        &self,
        lua: &Lua,
        action: impl FnOnce(&mut Running) -> Result<(), String>,
    ) -> mlua::Result<()> {
        let result = self.check_error().and_then(|()| {
            let mut app = self.app.borrow_mut();
            app.troubles.clear();
            self.error_was_read.set(false);
            self.meter.pause(|| action(&mut app))
        });
        result.map_err(|error| error_at_call(lua, &error))
    }
}

impl UserData for Handle {
    fn add_fields<F: UserDataFields<Self>>(fields: &mut F) {
        fields.add_field_method_get("model", |lua, this| {
            to_lua(lua, &this.app.borrow().model()).map_err(mlua::Error::external)
        });
        fields.add_field_method_get("error", |_, this| {
            let app = this.app.borrow();
            let error = app.troubles.last().map(|trouble| app.words_for(trouble));
            this.error_was_read.set(error.is_some());
            Ok(error)
        });
    }

    fn add_methods<M: UserDataMethods<Self>>(methods: &mut M) {
        methods.add_method("send", |lua, this, (id, payload): (String, LuaValue)| {
            this.act(lua, |app| {
                let payload = from_lua(payload, "payload").map_err(|error| error.to_string())?;
                let message = message(app, &id, payload)?;
                app.send(message)
            })
        });
        methods.add_method("wait", |lua, this, ms: f64| {
            this.act(lua, |app| app.wait(ms.max(0.0) as u64))
        });
        methods.add_method("reopen", |lua, this, ()| this.act(lua, Running::reopen));
        methods
            .add_method("shows", |_, this, text: String| Ok(shows(&this.app.borrow().view, &text)));
        methods.add_method("tree", |_, this, ()| Ok(outline(&this.app.borrow().view)));
        methods.add_method("file", |lua, this, path: String| {
            this.app.borrow().file(&path).map_err(|error| error_at_call(lua, &error))
        });
        methods.add_method("answer_shell", |lua, this, (command, answer): (String, LuaValue)| {
            let answer = from_lua(answer, "answer");
            let answer = answer.map_err(|error| error_at_call(lua, &error.to_string()))?;
            let mut payload = json!({ "command": command, "stdout": "", "stderr": "", "code": 0 });
            match answer {
                Value::Object(fields) => {
                    fields.into_iter().for_each(|(name, value)| payload[name] = value);
                }
                Value::String(text) => payload["stdout"] = json!(text),
                other => payload["stdout"] = json!(other.to_string()),
            }
            let mut app = this.app.borrow_mut();
            has_room(&app, command.len() + payload.to_string().len())
                .map_err(|error| error_at_call(lua, error))?;
            app.shell_answers.insert(command, payload);
            Ok(())
        });
        methods.add_method("answer_service", |lua, this, (tool, answer): (String, LuaValue)| {
            let answer = from_lua(answer, "answer");
            let answer = answer.map_err(|error| error_at_call(lua, &error.to_string()))?;
            let mut app = this.app.borrow_mut();
            has_room(&app, tool.len() + answer.to_string().len())
                .map_err(|error| error_at_call(lua, error))?;
            app.service_answers.insert(tool, answer);
            Ok(())
        });
        methods.add_method("answer_agent", |lua, this, text: String| {
            let mut app = this.app.borrow_mut();
            has_room(&app, text.len()).map_err(|error| error_at_call(lua, error))?;
            app.agent_answers.push_back(text);
            Ok(())
        });
    }
}

/// The prepared answers are outside of the sandbox, so its limit doesn't count them.
fn has_room(app: &Running, bytes: usize) -> Result<(), &'static str> {
    let of_agent: usize = app.agent_answers.iter().map(String::len).sum();
    let others = app.shell_answers.values().chain(app.service_answers.values());
    let of_others: usize = others.map(|it| it.to_string().len()).sum();
    if of_agent + of_others + bytes > MAX_ANSWERS {
        return Err("the prepared answers of a test are 1 MB at most");
    }
    Ok(())
}

/// What a person would cause with a widget. Fails when they couldn't.
fn message(app: &Running, id: &str, payload: Value) -> Result<Message, String> {
    let mut payload = match payload {
        Value::Object(fields) => fields,
        Value::Null => Map::new(),
        Value::Array(items) if items.is_empty() => Map::new(),
        _ => return Err("the payload must be a table such as { value = \"Rome\" }".into()),
    };
    // Lua counts from 1.
    if let Some(index) = payload.get("index").and_then(Value::as_i64) {
        payload.insert("index".into(), json!(index - 1));
    }
    let id = match payload.get("arg") {
        Some(Value::String(arg)) if !id.contains(':') => format!("{id}:{arg}"),
        Some(Value::Number(arg)) if !id.contains(':') => format!("{id}:{arg}"),
        _ => id.to_string(),
    };
    let (name, arg) = id.split_once(':').map_or((&*id, None), |(name, arg)| (name, Some(arg)));
    let can_send = |widget: &&_| is_control(widget);
    let widget = nodes(&app.view).into_iter().filter(can_send).find(|node| node.id() == Some(&id));
    match widget {
        Some(widget) => complete(widget, &mut payload)?,
        None if app.view.menu_items().any(|item| item.id == id && !item.disabled) => {}
        None if app.listed.iter().any(|listed| listed == name) => {}
        None => return Err(nothing_called(app, &id)),
    }
    if let Some(arg) = arg {
        payload.insert("arg".into(), json!(arg));
    }
    Ok(Message::new(Actor::Human, &app.id, name, Value::Object(payload)))
}

/// Windows and scroll areas have an id, but send nothing.
fn is_control(node: &UiNode) -> bool {
    node.id().is_some() && !matches!(node, UiNode::Window { .. } | UiNode::Scroll { .. })
}

fn nothing_called(app: &Running, id: &str) -> String {
    let widgets = nodes(&app.view).into_iter().filter(|node| is_control(node));
    let ids: Vec<&str> = widgets.filter_map(|node| node.id()).collect();
    let mut names: Vec<String> =
        ids.iter().take(MAX_NAMES).map(|name| format!("`{name}`")).collect();
    if ids.len() > MAX_NAMES {
        names.push(format!("{} more", ids.len() - MAX_NAMES));
    }
    let names = if names.is_empty() { "nothing to use".into() } else { names.join(", ") };
    let mut text = format!("no widget is called `{id}` now. The view has {names}");
    if !app.listed.is_empty() {
        text += &format!(". `app.messages` has {}", app.listed.join(", "));
    }
    text
}
