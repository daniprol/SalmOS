//! Saves the desktop after every step and brings it back at the next start.

use os_core::{AppState, OsError};
use serde::{Deserialize, Serialize};

use super::{DEFAULT_THEME, Rect, Window};
use crate::history::History;
use crate::runtime::{RECENT_EVENTS, Runtime};

/// The name of the session among the store's values.
const SESSION: &str = "session";

#[derive(Default, Serialize, Deserialize)]
struct Session {
    theme: String,
    /// How many changes are in effect. `None` before the first session.
    position: Option<usize>,
    /// The latest event, to find the recent ones without reading the whole bus.
    last_seq: u64,
    /// The changes that agents made to the menu bar.
    #[serde(default)]
    bar: Option<AppState>,
    /// Back to front.
    windows: Vec<SavedWindow>,
}

#[derive(Serialize, Deserialize)]
struct SavedWindow {
    id: String,
    app_id: String,
    source: Option<String>,
    rect: Rect,
    unzoomed: Option<Rect>,
    minimized: bool,
    error: Option<String>,
    state: AppState,
}

impl Runtime {
    pub(crate) fn save_session(&mut self) -> Result<(), OsError> {
        let windows = self.windows.iter().map(|window| SavedWindow {
            id: window.id.clone(),
            app_id: window.app_id.clone(),
            source: window.source.clone(),
            rect: window.rect,
            unzoomed: window.unzoomed,
            minimized: window.minimized,
            error: window.error.clone(),
            // System apps keep their model out of the history, but the next start needs it.
            state: AppState { model: window.app.state_json(), ..window.app.snapshot() },
        });
        let session = Session {
            theme: self.theme.clone(),
            position: Some(self.history.position()),
            last_seq: self.last_seq(),
            bar: self.bar.as_ref().map(|bar| bar.snapshot()),
            windows: windows.collect(),
        };
        self.store.set_value(SESSION, &serde_json::to_value(session)?)
    }

    /// Without a session, or with one from an incompatible version, the desktop starts empty.
    pub(crate) fn restore_session(&mut self) -> Result<(), OsError> {
        let saved = self.store.value(SESSION)?;
        let session: Session =
            saved.and_then(|value| serde_json::from_value(value).ok()).unwrap_or_default();

        let theme_exists = self.themes.iter().any(|(id, _)| *id == session.theme);
        self.theme = if theme_exists { session.theme } else { DEFAULT_THEME.into() };
        self.history = History::load(self.store.as_ref(), session.position)?;
        let recent = session.last_seq.saturating_sub(RECENT_EVENTS as u64);
        self.events = self.store.events_since(recent)?.into();
        while self.events.len() > RECENT_EVENTS {
            self.events.pop_front();
        }
        // An app that was removed, or can't read its old state, must not stop the others.
        if let (Some(bar), Some(state)) = (&mut self.bar, &session.bar) {
            let _ = bar.restore(state);
        }
        for saved in session.windows {
            if let Ok(window) = self.restore_window(saved) {
                self.windows.add(window);
            }
        }
        Ok(())
    }

    fn restore_window(&self, saved: SavedWindow) -> Result<Window, OsError> {
        let mut app = match &saved.source {
            Some(source) => (self.from_source)(&saved.app_id, source)?,
            None => self.registry.open(&saved.app_id)?,
        };
        app.restore(&saved.state)?;
        Ok(Window {
            id: saved.id,
            app,
            app_id: saved.app_id,
            source: saved.source,
            rect: saved.rect,
            unzoomed: saved.unzoomed,
            minimized: saved.minimized,
            error: saved.error,
            hint: None,
            busy: None,
        })
    }
}
