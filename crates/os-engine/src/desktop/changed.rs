//! What an agent changed in an installed app, such as Notes. It is gone when the window closes, unless the person
//! keeps it: then the app opens with the same changes each time, until they remove them.
//!
//! Kept changes stay the code of an agent. They run in the same sandbox, and a window with them asks as much as
//! one that an agent changed just now. An app that an agent made as a whole is kept in [`crate::drawer`] instead.

use std::collections::BTreeMap;

use os_core::{App, AppState, ChangeKind, IconName, MenuItem, Message, OsError, Run, tr, tr_with};
use serde_json::json;

use super::{Window, was_patched};
use crate::builds::trial::is_error;
use crate::history::Author;
use crate::runtime::Runtime;

/// The name of the kept changes among the store's values.
const KEPT: &str = "kept_changes";

/// The patches that an installed app opens with, by its id. An original app is not in here.
pub(crate) type KeptChanges = BTreeMap<String, Vec<String>>;

impl Window {
    /// Whether it shows an installed app that an agent changed. A second view goes with its main window.
    pub(super) fn is_changed(&self) -> bool {
        self.source.is_none() && self.view_of.is_none() && was_patched(self.app.as_ref())
    }
}

impl Runtime {
    pub(crate) fn load_kept_changes(&mut self) -> Result<(), OsError> {
        let saved = self.store.value(KEPT)?;
        self.kept_changes =
            saved.and_then(|value| serde_json::from_value(value).ok()).unwrap_or_default();
        Ok(())
    }

    /// Starts an installed app with the changes that the person keeps. When they don't work any more, for example
    /// after an update of SalmOS, it is the original app, together with the words that say so.
    pub(crate) fn open_installed(
        &self,
        app_id: &str,
    ) -> Result<(Box<dyn App>, Option<String>), OsError> {
        let mut app = self.registry.open(app_id)?;
        let Some(patches) = self.kept_changes.get(app_id) else { return Ok((app, None)) };
        let changed = AppState { patches: patches.clone(), ..app.snapshot() };
        let reason = match app.restore(&changed) {
            Ok(()) if !is_error(&app.view()) => return Ok((app, None)),
            Ok(()) => tr("its window can't be shown").to_string(),
            Err(error) => error.to_string(),
        };
        let original = self.registry.open(app_id)?;
        let words = [("title", &original.title() as &dyn std::fmt::Display), ("reason", &reason)];
        let problem = tr_with("The changes that you keep in {title} don't work: {reason}", &words);
        Ok((original, Some(problem)))
    }

    fn is_kept(&self, window: &Window) -> bool {
        self.kept_changes.get(&window.app_id) == Some(&window.app.snapshot().patches)
    }

    /// `os.keep_changes`: from now on, the app of the window opens as it is now. With the id of a `run`, these
    /// are all the apps that it changed.
    pub(super) fn keep_changes(&mut self, message: &Message, by: &Author) -> Result<(), OsError> {
        let ids = match message.text("run") {
            Some(run) => self.windows_changed_by(run),
            None => vec![message.window_id.clone()],
        };
        let mut any_kept = false;
        for id in ids {
            let window = self.windows.find_mut(&id)?;
            if !window.is_changed() {
                continue;
            }
            let (app_id, title) = (window.app_id.clone(), window.app.title().to_string());
            let patches = window.app.snapshot().patches;
            // What the agent had read when it wrote the code goes along to the next windows.
            self.mark_kept(&id, &app_id);
            let label = tr_with("Kept the changes to {title}", &[("title", &title)]);
            self.change_kept(self.last_seq(), by, &id, label, patches)?;
            any_kept = true;
        }
        if any_kept { Ok(()) } else { Err(OsError::Invalid("there is no change to keep".into())) }
    }

    /// `os.remove_changes`: the window shows the original app again, and so does each new one.
    pub(super) fn remove_changes(&mut self, id: &str, by: &Author) -> Result<(), OsError> {
        let window = self.windows.find_mut(id)?;
        let is_changed = window.is_changed();
        let app_id = window.app_id.clone();
        if !is_changed && !self.can_remove(id) {
            return Err(OsError::Invalid("there is no change to remove".into()));
        }
        let title = self.title_of(id);
        let label = tr_with("Removed the changes to {title}", &[("title", &title)]);
        let seq = self.last_seq();
        self.change_kept(seq, by, id, label.clone(), Vec::new())?;
        if is_changed {
            let original = self.registry.open(&app_id)?;
            let window = self.windows.find_mut(id)?;
            let mut before = window.app.snapshot();
            let without = AppState { patches: Vec::new(), ..before.clone() };
            // The changes may have left data that the original app doesn't understand.
            if window.app.restore(&without).is_err() || is_error(&window.app.view()) {
                window.app = original;
            }
            let mut after = window.app.snapshot();
            if !window.app.undoes_model() {
                (before.model, after.model) = (json!({}), json!({}));
            }
            self.record(seq, by, id, label, ChangeKind::App { before, after })?;
        }
        self.set_error(id, None);
        self.forget_ideas(id);
        Ok(())
    }

    /// Whether the app of the window opens with changes, or would if they still worked.
    fn can_remove(&self, id: &str) -> bool {
        self.windows.get(id).is_some_and(|window| {
            window.source.is_none()
                && window.view_of.is_none()
                && self.kept_changes.contains_key(&window.app_id)
        })
    }

    /// Changes what an app opens with, as a part of the step `seq`.
    fn change_kept(
        &mut self,
        seq: u64,
        by: &Author,
        window_id: &str,
        label: String,
        after: Vec<String>,
    ) -> Result<(), OsError> {
        let Some(app) = self.windows.get(window_id).map(|window| window.app_id.clone()) else {
            return Ok(());
        };
        let before = self.kept_changes.get(&app).cloned().unwrap_or_default();
        if before == after {
            return Ok(());
        }
        self.put_kept(&app, &after)?;
        self.record(seq, by, window_id, label, ChangeKind::ChangesKept { app, before, after })
    }

    /// Without patches, the app opens as the original again.
    pub(crate) fn put_kept(&mut self, app_id: &str, patches: &[String]) -> Result<(), OsError> {
        let mut kept = self.kept_changes.clone();
        if patches.is_empty() {
            kept.remove(app_id);
        } else {
            kept.insert(app_id.into(), patches.into());
        }
        self.store.set_value(KEPT, &serde_json::to_value(&kept)?)?;
        self.kept_changes = kept;
        self.version += 1;
        Ok(())
    }

    /// The windows that look exactly as their app opens, with changes.
    pub(crate) fn windows_as_kept(&self) -> Vec<String> {
        let kept = self.windows.iter().filter(|it| it.is_changed() && self.is_kept(it));
        kept.map(|window| window.id.clone()).collect()
    }

    /// Somebody took back what an agent did, in windows that looked as their app opens. Then the app doesn't open
    /// with what they took back either. It is a part of the step `seq`.
    pub(crate) fn take_back_kept(
        &mut self,
        seq: u64,
        by: &Author,
        windows: &[String],
    ) -> Result<(), OsError> {
        for id in windows {
            let Some(window) = self.windows.get(id).filter(|it| !self.is_kept(it)) else {
                continue;
            };
            let patches = window.app.snapshot().patches;
            let title = window.app.title().to_string();
            let label = tr_with("Removed the changes to {title}", &[("title", &title)]);
            self.change_kept(seq, by, id, label, patches)?;
        }
        Ok(())
    }

    /// Whether the person can keep what a run changed, and whether they did, see [`Run::can_keep`].
    pub(crate) fn mark_keepable(&self, run: &mut Run) {
        // It is asked for each picture, and most of the time nothing is changed.
        if !self.windows.iter().any(Window::is_changed) {
            return;
        }
        let windows = self.windows_changed_by(&run.id);
        let is_kept = |id: &String| self.windows.get(id).is_some_and(|it| self.is_kept(it));
        run.is_kept = !windows.is_empty() && windows.iter().all(is_kept);
        run.can_keep = !windows.is_empty() && !run.is_kept;
    }

    /// The open windows of installed apps that still have a change of this run.
    fn windows_changed_by(&self, run: &str) -> Vec<String> {
        let mut ids = self.patched_by(run);
        ids.retain(|id| self.windows.get(id).is_some_and(Window::is_changed));
        ids
    }

    /// What the marks in the titles say, by the id of the window.
    pub(super) fn changed_windows(&self) -> BTreeMap<String, String> {
        let words = |window: &Window| {
            if self.is_kept(window) {
                tr("Changed by the agent. It opens like this each time")
            } else {
                tr("Changed by the agent. The change goes away when the window closes")
            }
        };
        let changed = self.windows.iter().filter(|window| window.is_changed());
        changed.map(|window| (window.id.clone(), words(window).into())).collect()
    }

    /// The items about changes in the menu of a title.
    pub(super) fn change_items(&self, window: &Window) -> Vec<MenuItem> {
        let mut items = Vec::new();
        if window.is_changed() {
            let words = tr("Show what changed");
            items.push(MenuItem::new("os.show_changes", words, IconName::Agent));
        }
        if window.is_changed() && !self.is_kept(window) {
            items.push(MenuItem::new("os.keep_changes", tr("Keep changes"), IconName::Pin));
        }
        if window.is_changed() || self.can_remove(&window.id) {
            items.push(MenuItem::new("os.remove_changes", tr("Remove changes"), IconName::Undo));
        }
        items
    }
}

#[cfg(test)]
#[path = "changed_tests.rs"]
mod tests;
