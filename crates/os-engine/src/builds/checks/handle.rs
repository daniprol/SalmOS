//! `app` in a test: what a person can do and see, and a few things that only a test needs.
//!
//! | In Lua | What it does |
//! | :-- | :-- |
//! | `app:send(id, payload)` | Uses a widget, or sends one of `app.messages` |
//! | `app:wait(ms)` | Lets time go by, so that timers go off |
//! | `app:reopen()` | Closes the window and opens a new one, with the same files |
//! | `app:show_part(name, show)` | Shows this one of `app.parts`, as another window does |
//! | `app:shows(text)` | Whether the view has this text |
//! | `app:tree()` | The view as text |
//! | `app:file(path)` | The text of a file, or nil |
//! | `app:same_as_task(path)` | Fails unless the file is what the task wrote that the app is made from |
//! | `app.model` | A copy of the model as it is now |
//! | `app.error` | The error that the last `send` or `wait` led to, or nil |
//! | `app.notified` | What the app told the person last with `cmd.notify`: `{ title, text }`, or nil |
//! | `app.told` | What the app told last with `cmd.tell`: `{ event, fields }`, or nil |
//! | `app.opened` | What the app opened last with `cmd.open`: `{ path, line }`, or nil |
//! | `app:answer_shell(command, answer)` | What a command will print |
//! | `app:answer_service(tool, answer)` | What a tool of an outside service will answer |
//! | `app:answer_fetch(address, data)` | What a website will give: a table for JSON, or a text |
//! | `app:answer_moved(address, new)` | That a website sends whoever asks to this address, on another one |
//! | `app:answer_agent(text)` | What the agent will say to the next question |
//!
//! An error that the person would see makes the test fail, unless the test reads `app.error`.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Instant;

use mlua::{Lua, UserData, UserDataFields, UserDataMethods, Value as LuaValue};
use os_core::{Actor, Message, UiNode};
use serde_json::{Map, Value, json};

use super::problems::short;
use super::running::Running;
use super::shown::{outline, shows};
use super::stage::Stage;
use super::vocabulary::Notebook;
use super::widgets::{complete, nodes};
use crate::builds::code::WROTE;
use crate::lua::data::{from_lua, shift_positions, to_lua};
use crate::lua::error_at_call;
use crate::lua::meter::Meter;

/// How many widgets a message about a wrong name lists.
const MAX_NAMES: usize = 30;
/// How many bytes all prepared answers of a test have.
const MAX_ANSWERS: usize = 1024 * 1024;
/// How much of a line that is different is shown.
const MAX_LINE: usize = 200;

#[derive(Clone)]
pub struct Handle {
    pub app: Rc<RefCell<Running>>,
    /// Of the sandbox of the tests. What the app does has limits of its own.
    meter: Rc<Meter>,
    error_was_read: Rc<Cell<bool>>,
    notebook: Rc<RefCell<Notebook>>,
}

impl Handle {
    pub fn new(app: Running, meter: Rc<Meter>, notebook: Rc<RefCell<Notebook>>) -> Handle {
        let app = Rc::new(RefCell::new(app));
        Handle { app, meter, error_was_read: Rc::new(Cell::new(false)), notebook }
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
        fields.add_field_method_get("notified", |lua, this| {
            let app = this.app.borrow();
            let notice = app.notified.as_ref();
            let notice =
                notice.map_or(Value::Null, |(title, text)| json!({ "title": title, "text": text }));
            to_lua(lua, &notice).map_err(mlua::Error::external)
        });
        fields.add_field_method_get("told", |lua, this| {
            let app = this.app.borrow();
            let told = app.told.as_ref();
            let told = told
                .map_or(Value::Null, |(event, fields)| json!({ "event": event, "fields": fields }));
            to_lua(lua, &told).map_err(mlua::Error::external)
        });
        fields.add_field_method_get("opened", |lua, this| {
            let app = this.app.borrow();
            let opened = app.opened.as_ref();
            let opened =
                opened.map_or(Value::Null, |(path, line)| json!({ "path": path, "line": line }));
            to_lua(lua, &opened).map_err(mlua::Error::external)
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
        methods.add_method("show_part", |lua, this, (name, show): (String, String)| {
            this.act(lua, |app| app.show_part(&name, &show))
        });
        methods
            .add_method("shows", |_, this, text: String| Ok(shows(&this.app.borrow().view, &text)));
        methods.add_method("tree", |_, this, ()| Ok(outline(&this.app.borrow().view)));
        methods.add_method("file", |lua, this, path: String| {
            this.app.borrow().file(&path).map_err(|error| error_at_call(lua, &error))
        });
        methods.add_method("same_as_task", |lua, this, path: String| {
            let same = same_as_task(&this.app.borrow(), &path);
            same.map_err(|error| error_at_call(lua, &error))?;
            this.notebook.borrow_mut().same_as_task.insert(path);
            Ok(())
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
        methods.add_method("answer_fetch", |lua, this, (address, data): (String, LuaValue)| {
            let data = from_lua(data, "data");
            let data = data.map_err(|error| error_at_call(lua, &error.to_string()))?;
            let name = if data.is_string() { "text" } else { "data" };
            let mut app = this.app.borrow_mut();
            has_room(&app, address.len() + data.to_string().len())
                .map_err(|error| error_at_call(lua, error))?;
            app.fetch_answers.insert(address, json!({ name: data }));
            Ok(())
        });
        methods.add_method("answer_moved", |lua, this, (address, moved): (String, String)| {
            let mut app = this.app.borrow_mut();
            has_room(&app, address.len() + moved.len())
                .map_err(|error| error_at_call(lua, error))?;
            app.fetch_answers.insert(address, json!({ "moved": moved }));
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

/// Compares a file of the app with the one that the task wrote. Spaces at the end of a line and empty
/// lines at the end of the file don't count.
fn same_as_task(app: &Running, path: &str) -> Result<(), String> {
    let Some(expected) = app.files.get(&format!("{WROTE}{path}")) else {
        let known: Vec<&str> =
            app.files.keys().filter_map(|known| known.strip_prefix(WROTE)).collect();
        let known = if known.is_empty() { "nothing".into() } else { known.join(", ") };
        return Err(format!("the task wrote no `{path}`. It wrote {known}"));
    };
    let Some(actual) = app.file(path)? else {
        return Err(format!("the app has not written `{path}`"));
    };
    let mut lines = (expected.trim_end().lines().map(str::trim_end), actual.trim_end().lines());
    for number in 1.. {
        match (lines.0.next(), lines.1.next().map(str::trim_end)) {
            (None, None) => break,
            (expected, actual) if expected == actual => {}
            (expected, actual) => {
                let show = |line: Option<&str>| match line {
                    Some(line) => format!("{:?}", short(line, MAX_LINE)),
                    None => "nothing".into(),
                };
                let (expected, actual) = (show(expected), show(actual));
                return Err(format!(
                    "`{path}` is not what the task wrote. Line {number} is {actual}, and was {expected}"
                ));
            }
        }
    }
    Ok(())
}

/// The prepared answers are outside of the sandbox, so its limit doesn't count them.
fn has_room(app: &Running, bytes: usize) -> Result<(), &'static str> {
    let of_agent: usize = app.agent_answers.iter().map(String::len).sum();
    let others = app.shell_answers.values().chain(app.service_answers.values());
    let others = others.chain(app.fetch_answers.values());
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
    shift_positions(&mut payload, -1);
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
