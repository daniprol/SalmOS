//! Shows the person what an agent changed in a window: which parts each screen outlines for a moment, and the words
//! beside the star in the title. [`super::differing`] finds the parts.
//!
//! It is only for the eye: nothing is stored, the app hears nothing of it, and a screen that comes later shows nothing.

use std::collections::BTreeMap;

use os_core::{AppState, OsError, Outlined, UiNode, to_translate, tr, tr_with};

use super::differing::{Difference, difference};
use crate::builds::trial::is_error;
use crate::runtime::Runtime;

/// More parts than this are one outline around all that is in the window.
const MAX_PARTS: usize = 6;

/// What the screens show, by the id of the window.
#[derive(Default)]
pub(crate) struct Shown {
    turn: u64,
    /// With the number of patches that the app had then. With others, the parts are not there any more.
    windows: BTreeMap<String, (usize, Outlined)>,
}

impl Runtime {
    /// An agent changed the app of a window that looked like `before`.
    pub(crate) fn outline_change(&mut self, window_id: &str, before: &UiNode) {
        let Some(window) = self.windows.get(window_id) else { return };
        let difference = difference(before, &window.app.view());
        let patches = window.app.snapshot().patches.len();
        self.shown.turn += 1;
        let turn = self.shown.turn;
        let outlined = outlined(difference, turn);
        self.shown.windows.retain(|id, _| self.windows.get(id).is_some());
        self.shown.windows.insert(window_id.into(), (patches, outlined));
        self.version += 1;
    }

    /// `os.show_changes`: outlines all that is different from the original app. That one gets the same data, so
    /// that what the person did since is no change.
    pub(super) fn show_changes(&mut self, id: &str) -> Result<(), OsError> {
        let window = self.windows.find_mut(id)?;
        if !window.is_changed() {
            return Err(OsError::Invalid("there is no change to show".into()));
        }
        let without = AppState { patches: Vec::new(), ..window.app.snapshot() };
        let app_id = window.app_id.clone();
        let mut original = self.registry.open(&app_id)?;
        // The changes may have left data that the original app doesn't understand.
        if original.restore(&without).is_err() || is_error(&original.view()) {
            original = self.registry.open(&app_id)?;
        }
        self.outline_change(id, &original.view());
        Ok(())
    }

    pub(super) fn outlined(&self) -> BTreeMap<String, Outlined> {
        let is_there = |id: &str, patches: usize| {
            let window = self.windows.get(id);
            window.is_some_and(|window| window.app.snapshot().patches.len() == patches)
        };
        let shown = self.shown.windows.iter().filter(|(id, (patches, _))| is_there(id, *patches));
        shown.map(|(id, (_, outlined))| (id.clone(), outlined.clone())).collect()
    }
}

fn outlined(difference: Difference, turn: u64) -> Outlined {
    let Difference { parts, new, changed, removed } = difference;
    if parts.len() > MAX_PARTS || parts.iter().any(|part| part.path.is_empty()) {
        return Outlined {
            turn,
            words: vec![tr("New look").into()],
            parts: vec![Default::default()],
        };
    }
    let count = |count: usize, one: &'static str, many: &'static str| match count {
        0 => None,
        1 => Some(tr(one).to_string()),
        _ => Some(tr_with(many, &[("count", &count)])),
    };
    let words = [
        count(new, to_translate("parts|1 new"), to_translate("parts|{count} new")),
        count(changed, to_translate("parts|1 changed"), to_translate("parts|{count} changed")),
        count(removed, to_translate("parts|1 removed"), to_translate("parts|{count} removed")),
    ];
    let mut words: Vec<String> = words.into_iter().flatten().collect();
    if words.is_empty() {
        words.push(tr("Works differently now").into());
    }
    Outlined { turn, words, parts }
}

#[cfg(test)]
#[path = "outlined_tests.rs"]
mod tests;
