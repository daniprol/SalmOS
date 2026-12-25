//! What apps remember. An app names some fields of its model in `app.remember`. The OS keeps them when
//! the window closes and puts them into the model of the next window, so an app needs no file, no
//! capability and no question to the person for its own data.
//!
//! There is one JSON file for each app, in a folder of the drawer that no app and no agent can reach.

use std::collections::BTreeMap;
use std::fs;
use std::io::ErrorKind;
use std::path::PathBuf;

use os_core::{App, AppState, OsError};
use serde_json::{Map, Value};

use crate::desktop::Window;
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

    fn write(&mut self, app: &str, data: Value) -> Result<(), OsError> {
        if self.known.get(app) == Some(&data) {
            return Ok(());
        }
        let path = self.path(app);
        let failed = |error| OsError::File(format!("{}: {error}", path.display()));
        fs::create_dir_all(&self.folder).map_err(failed)?;
        // A crash in the middle must not leave half of it.
        let new = path.with_extension("new");
        let written = fs::write(&new, data.to_string()).and_then(|()| fs::rename(&new, &path));
        written.map_err(failed)?;
        self.known.insert(app.into(), data);
        Ok(())
    }
}

/// The fields of the model that the app wants to keep. `None` when it keeps nothing.
pub(crate) fn remembered(app: &dyn App) -> Option<Value> {
    let names = app.remembers();
    if names.is_empty() {
        return None;
    }
    let model = app.snapshot().model;
    let field = |name: String| Some((name.clone(), model.get(&name)?.clone()));
    Some(Value::Object(names.into_iter().filter_map(field).collect()))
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
    /// Keeps what the open apps want to remember.
    pub(crate) fn save_memories(&mut self) -> Result<(), OsError> {
        let mut result = Ok(());
        for window in self.windows.iter() {
            if let Some(data) = remembered(window.app.as_ref())
                && let Some(id) = self.memory_id(window)
            {
                result = result.and(self.memory.write(&id, data));
            }
        }
        result
    }

    /// The open window that writes this memory. A second one would not know what the first one
    /// remembers.
    pub(crate) fn window_with_memory(&self, app_id: &str) -> Option<String> {
        let is_it = |window: &&Window| {
            !window.app.remembers().is_empty() && self.memory_id(window).as_deref() == Some(app_id)
        };
        self.windows.iter().find(is_it).map(|window| window.id.clone())
    }

    /// The name under which `os.open` opens the app of a window. Another app that has only the same
    /// name, an older version, or an app that is not in the drawer has none, and remembers nothing.
    fn memory_id(&self, window: &Window) -> Option<String> {
        let app_id = &window.app_id;
        match &window.source {
            _ if window.trial.is_some() => None,
            None => self.registry.has(app_id).then(|| app_id.clone()),
            Some(source) if self.saved_code(app_id).as_ref() == Some(source) => {
                Some(app_id.clone())
            }
            Some(source) => self.saved_as(source, window).map(String::from),
        }
    }
}
