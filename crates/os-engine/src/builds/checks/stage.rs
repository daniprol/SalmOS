//! The app of a build before it does anything: its code, its folder and its clock.

use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::Path;
use std::rc::Rc;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use os_core::OsError;

use super::running::Running;
use super::tested::Code;
use crate::builds::code::{Files, REMEMBERED, in_parts, samples};
use crate::builds::room::Room;
use crate::desktop::check_view;
use crate::lua::sandbox::{Sandbox, readable};

/// What `os.time()` says, in milliseconds.
pub type Clock = Rc<Cell<u64>>;

/// The app of a build, and where it runs.
pub struct Stage<'a> {
    pub id: &'a str,
    pub files: Rc<Files>,
    pub code: Code,
    pub folder: &'a Path,
}

impl Stage<'_> {
    pub fn has_samples(&self) -> bool {
        samples(&self.files).next().is_some() || self.files.contains_key(REMEMBERED)
    }

    /// Loads the app. The caller goes on with [`Running::restart`].
    pub fn load(&self) -> Result<Running, String> {
        let explain = |error: OsError| in_words(&self.files, self.id, &error.to_string());
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
        let clock = Rc::new(Cell::new(now.as_millis() as u64));
        let (tested, view) = self.code.load(self.id, &clock).map_err(explain)?;
        let app = tested.app();
        let capabilities = app.capabilities();
        check_view(&view, self.id, &capabilities, true).map_err(explain)?;
        let model = app.state_json();
        if let Some(name) = app.remembers().iter().find(|name| model.get(name).is_none()) {
            return Err(format!("`app.remember` has `{name}`, and `init` returns no such field"));
        }
        let room = Room::fresh(self.folder, &Files::new()).map_err(explain)?;
        let first = (app.snapshot(), view.clone(), clock.get());
        Ok(Running {
            id: self.id.into(),
            files: self.files.clone(),
            capabilities,
            listed: tested.listed_messages(),
            app: tested,
            code: self.code.clone(),
            room,
            clock,
            timers: Vec::new(),
            queue: VecDeque::new(),
            shell_answers: BTreeMap::new(),
            agent_answers: VecDeque::new(),
            service_answers: BTreeMap::new(),
            fetch_answers: BTreeMap::new(),
            notified: None,
            told: None,
            opened: None,
            documents: BTreeSet::new(),
            part: None,
            troubles: Vec::new(),
            view,
            views: Vec::new(),
            first,
            ends: Instant::now(),
        })
    }
}

/// Lets `os.time()` and `os.date()` follow this clock. Code that made a copy of them earlier keeps the
/// real one.
pub fn set_clock(sandbox: &Sandbox, clock: &Clock) -> Result<(), OsError> {
    let clock = clock.clone();
    let now = sandbox.lua().create_function(move |_, ()| Ok(clock.get() / 1000));
    // An error gets the line that called, and not one of these.
    let code = "local now, date, time = ..., os.date, os.time
                local function try(f, ...)
                  local ok, result = pcall(f, ...)
                  if not ok then error(result, 3) end
                  return result
                end
                function os.time(at) local t = at and try(time, at) or now() return t end
                function os.date(format, at) local d = try(date, format, at or now()) return d end";
    sandbox.run("clock", code, now.map_err(readable)?)
}

/// With the names and lines of the build's own files.
pub fn in_words(files: &Files, id: &str, error: &str) -> String {
    in_parts(files, id, error).replace("Lua error: ", "")
}
