//! What wakes the agent: a day comes, a file changes, or an app tells something. Each [`Wait`] is compared by plain code.

use std::collections::BTreeMap;
use std::fs::Metadata;
use std::path::Path;
use std::time::UNIX_EPOCH;

use os_core::{Matter, MatterState, OsError, Tells, Wait};
use serde_json::{Value, json};

use super::MATTER;
use crate::lua::local_times;
use crate::runtime::Runtime;

const MINUTE_MS: u64 = 60_000;
/// How many files of a folder count.
const MAX_FILES: usize = 2_000;

/// Something happened. The same thing once more is no news before the agent knows about the first time.
fn happened(matter: &mut Matter, wait: Wait) {
    let new = matter.given.min(matter.woken_by.len());
    if !matter.woken_by[new..].contains(&wait) {
        matter.woken_by.push(wait);
    }
}

impl Runtime {
    /// Every event that an app here can tell.
    pub(crate) fn all_tells(&self) -> BTreeMap<String, Tells> {
        let known = self.registry.infos().into_iter().map(|info| (info.id, info.tells));
        let saved = self.drawer.apps().map(|app| (app.info.id.clone(), app.info.tells.clone()));
        let open = self.windows.iter().filter(|window| window.trial.is_none());
        let open = open.map(|window| (window.app_id.clone(), window.app.tells()));
        known.chain(saved).chain(open).filter(|(_, tells)| !tells.is_empty()).collect()
    }

    /// Whether the agent can wait for this at all. The error says what would work.
    pub(crate) fn check_wait(&self, wait: &Wait) -> Result<(), OsError> {
        match wait {
            Wait::Day { .. } => Ok(()),
            Wait::File { path } => self.workspace.resolve(path).map(|_| ()),
            Wait::Told { app, event, fields } => {
                let tells = self.all_tells();
                let known = tells.get(app).and_then(|tells| tells.get(event));
                let is_known =
                    known.is_some_and(|known| fields.keys().all(|it| known.contains_key(it)));
                if is_known {
                    return Ok(());
                }
                Err(OsError::Invalid(format!("the apps tell only this: {}", json!(tells))))
            }
        }
    }

    /// An app told something, see [`os_core::Command::Tell`]. Nobody gets the fields.
    pub(crate) fn hear(&mut self, app: &str, event: &str, fields: &BTreeMap<String, Value>) {
        let mut is_wanted = false;
        for matter in &mut self.matters.all {
            for wait in matter.waits.clone() {
                if wait.is_told(app, event, fields) {
                    happened(matter, wait);
                    is_wanted = true;
                }
            }
        }
        if is_wanted {
            self.save_matters();
        }
    }

    /// Looks at the files that somebody waits for. Also after a start, because they can change without SalmOS.
    pub(crate) fn look_at_awaited_files(&mut self) {
        let mut is_changed = false;
        for index in 0..self.matters.all.len() {
            let now = self.looks_of_files(&self.matters.all[index].waits);
            let matter = &mut self.matters.all[index];
            for (path, look) in &now {
                if matter.files.get(path) != Some(look) {
                    happened(matter, Wait::File { path: path.clone() });
                    is_changed = true;
                }
            }
            matter.files = now;
        }
        if is_changed {
            self.save_matters();
        }
    }

    /// How each file that is waited for looks now: when it changed and how long it is. Another computer would see
    /// other times, so whoever moves a work there looks once more.
    pub(super) fn looks_of_files(&self, waits: &[Wait]) -> BTreeMap<String, String> {
        let paths = waits.iter().filter_map(|wait| match wait {
            Wait::File { path } => Some(path),
            _ => None,
        });
        let look = |path: &String| {
            let full = self.workspace.resolve(path).ok()?;
            Some((path.clone(), look_of(&full)))
        };
        paths.filter_map(look).collect()
    }

    /// Wakes the agent for everything that happened, unless it is still at it.
    pub(in crate::runtime) fn wake_agent(&mut self) {
        self.look_at_calendar();
        let is_ready = |matter: &&Matter| {
            matter.state == MatterState::Waiting
                && !matter.woken_by.is_empty()
                && !self.harness.is_at_work(&format!("{MATTER}{}", matter.id))
        };
        let ready: Vec<u64> = self.matters.all.iter().filter(is_ready).map(|it| it.id).collect();
        for id in ready {
            if let Err(error) = self.start_round(id) {
                self.show_error("", error.to_string());
            }
        }
    }

    /// A day that was missed while SalmOS was closed counts too.
    fn look_at_calendar(&mut self) {
        let now = (self.clock)();
        if self.matters.minute == now / MINUTE_MS || self.matters.all.is_empty() {
            return;
        }
        self.matters.minute = now / MINUTE_MS;
        let Some(time) = local_times(&[now]).ok().and_then(|mut times| times.pop()) else { return };
        let mut is_changed = false;
        for matter in &mut self.matters.all {
            let is_due = |wait: &Wait| wait.moment().is_some_and(|moment| moment <= time);
            for wait in matter.waits.extract_if(.., |wait| is_due(wait)).collect::<Vec<_>>() {
                happened(matter, wait);
                is_changed = true;
            }
        }
        if is_changed {
            self.save_matters();
        }
    }
}

/// Such as `1-1767171600123-340`: how many files, when the newest changed, and how long they are together. Empty when
/// there is nothing.
fn look_of(path: &Path) -> String {
    let Ok(about) = path.metadata() else { return String::new() };
    let files: Vec<Metadata> = match path.read_dir() {
        Err(_) => vec![about],
        Ok(entries) => {
            let files = entries.flatten().filter_map(|entry| entry.path().metadata().ok());
            files.filter(Metadata::is_file).take(MAX_FILES).collect()
        }
    };
    let changed = |file: &Metadata| {
        let since = file.modified().ok()?.duration_since(UNIX_EPOCH).ok()?;
        Some(since.as_millis())
    };
    let newest = files.iter().filter_map(changed).max().unwrap_or_default();
    let bytes: u64 = files.iter().map(Metadata::len).sum();
    format!("{}-{newest}-{bytes}", files.len())
}
