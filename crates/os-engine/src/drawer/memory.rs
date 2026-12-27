//! What apps remember. An app names some fields of its model in `app.remember`. The OS keeps them when
//! the window closes and puts them into the model of the next window, so an app needs no file, no
//! capability and no question to the person for its own data.
//!
//! The window that `os.open` made keeps the memory of its app, see [`Window::memory`]. A window that an
//! agent makes with the same code has none.
//!
//! There is one JSON file for each app, in a folder of the drawer that no app and no agent can reach.

use std::collections::BTreeMap;
use std::fs;
use std::io::ErrorKind;
use std::path::PathBuf;

use os_core::{App, AppState, OsError};
use serde_json::{Map, Value};

use crate::desktop::Window;
use crate::effects::safe_write;
use crate::runtime::Runtime;

const FOLDER: &str = "memory";

pub struct Memory {
    folder: PathBuf,
    /// What is in the files that were used since the start.
    known: BTreeMap<String, Value>,
}

impl Memory {
    /// The memory of the apps in this drawer.
    pub fn open(drawer: &std::path::Path) -> Memory {
        Memory { folder: drawer.join(FOLDER), known: BTreeMap::new() }
    }

    fn path(&self, app: &str) -> PathBuf {
        self.folder.join(format!("{app}.json"))
    }

    pub fn has(&self, app: &str) -> bool {
        self.path(app).exists()
    }

    /// What the app has remembered. A file that can't be read is an error, so that nothing is ever
    /// written over it.
    pub fn read(&mut self, app: &str) -> Result<Option<Value>, OsError> {
        if let Some(known) = self.known.get(app) {
            return Ok(Some(known.clone()));
        }
        let path = self.path(app);
        let failed = |error: String| OsError::File(format!("{}: {error}", path.display()));
        let text = match fs::read_to_string(&path) {
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
            text => text.map_err(|error| failed(error.to_string()))?,
        };
        let data: Value = serde_json::from_str(&text).map_err(|error| failed(error.to_string()))?;
        self.known.insert(app.into(), data.clone());
        Ok(Some(data))
    }

    /// Keeps these fields. Others that an older version of the app had stay as they are, so that the
    /// person can go back to it.
    pub(super) fn write(&mut self, app: &str, fields: Map<String, Value>) -> Result<(), OsError> {
        let old = self.read(app)?;
        let mut data = old.as_ref().and_then(Value::as_object).cloned().unwrap_or_default();
        data.extend(fields);
        let data = Value::Object(data);
        if old.as_ref() == Some(&data) || old.is_none() && data == Value::Object(Map::new()) {
            return Ok(());
        }
        let path = self.path(app);
        let failed = |error| OsError::File(format!("{}: {error}", path.display()));
        fs::create_dir_all(&self.folder).map_err(failed)?;
        safe_write::write(&path, &data.to_string()).map_err(failed)?;
        self.known.insert(app.into(), data);
        Ok(())
    }
}

/// The fields of the model that the app wants to keep.
pub(crate) fn remembered(app: &dyn App) -> Map<String, Value> {
    let names = app.remembers();
    if names.is_empty() {
        return Map::new();
    }
    let model = app.keeps();
    let field = |name: String| Some((name.clone(), model.get(&name)?.clone()));
    names.into_iter().filter_map(field).collect()
}

/// Puts what an app has remembered into its model. A field that it doesn't remember any more, such as
/// one of an older version, stays out.
pub(crate) fn recall(app: &mut dyn App, data: &Value) -> Result<(), OsError> {
    let AppState { mut model, patches } = app.snapshot();
    let none = Map::new();
    let data = data.as_object().unwrap_or(&none);
    for name in app.remembers() {
        if let (Some(value), Value::Object(fields)) = (data.get(&name), &mut model) {
            fields.insert(name, value.clone());
        }
    }
    app.restore(&AppState { model, patches })
}

impl Runtime {
    /// Keeps what the open apps want to remember. A window whose data can't be kept says so.
    pub(crate) fn save_memories(&mut self) {
        let ids: Vec<String> = self.windows.iter().map(|window| window.id.clone()).collect();
        for id in ids {
            if let Err(error) = self.save_memory(&id) {
                self.show_error(&id, error.to_string());
            }
        }
    }

    /// The same for one window, which may be about to close. The next window gets the marks of this
    /// one from the app, see [`crate::origin`], because it gets the same words.
    pub(crate) fn save_memory(&mut self, window_id: &str) -> Result<(), OsError> {
        let window = self.windows.get(window_id);
        let Some((app, window)) = window.and_then(|it| Some((it.memory.as_ref()?, it))) else {
            return Ok(());
        };
        let (app, fields) = (app.clone(), remembered(window.app.as_ref()));
        if !fields.is_empty() {
            self.mark_app(&app, &self.foreign_to_keep(window_id));
        }
        self.memory.write(&app, fields)
    }

    /// The window that keeps the memory of an app. There is only one, because a second one would not
    /// know what the first one remembers.
    pub(crate) fn window_with_memory(&self, app_id: &str) -> Option<String> {
        let is_it = |window: &&Window| window.memory.as_deref() == Some(app_id);
        self.windows.iter().find(is_it).map(|window| window.id.clone())
    }

    /// The person keeps the app of this window. It is the first one that remembers something for it,
    /// or it stays as it is: otherwise its data would take the place of others.
    pub(super) fn begin_memory(&mut self, window_id: &str, app_id: &str) {
        let is_free = !self.memory.has(app_id) && self.window_with_memory(app_id).is_none();
        if let Some(window) = self.windows.get_mut(window_id).filter(|_| is_free) {
            window.memory = window.memory.take().or_else(|| Some(app_id.into()));
        }
    }
}
