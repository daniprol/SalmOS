//! Saves the desktop after every step and brings it back at the next start. A closed window is
//! saved in the same way, so that undo can bring it back.

use os_core::{Actor, AppState, ChangeKind, Message, OsError, SavedWindow, Space, Timer};
use serde::{Deserialize, Serialize};
use serde_json::json;

use super::stand_in::StandIn;
use super::{DEFAULT_THEME, Window};
use crate::history::{Author, History, closed_label};
use crate::runtime::{RECENT_EVENTS, Runtime};

/// The name of the session among the store's values.
const SESSION: &str = "session";
/// The message to an app whose window is about to close, for apps that list it in `messages`.
const CLOSING: &str = "closing";

#[derive(Default, Serialize, Deserialize)]
struct Session {
    theme: String,
    /// The default theme of this version. Older ones didn't say it.
    #[serde(default = "first_default")]
    default_theme: String,
    /// How many changes are in effect. `None` before the first session.
    position: Option<usize>,
    /// The latest event, to find the recent ones without reading the whole bus.
    last_seq: u64,
    /// The changes that agents made to the taskbar.
    #[serde(default)]
    bar: Option<AppState>,
    /// Back to front.
    windows: Vec<SavedWindow>,
    /// The windows with a trial, which are over at the next start.
    #[serde(default)]
    trials: Vec<String>,
    /// Without those on other computers.
    #[serde(default)]
    spaces: Vec<Space>,
    #[serde(default)]
    in_space: Option<String>,
}

/// The default theme before SalmOS had one of its own.
fn first_default() -> String {
    "shadcn".into()
}

impl Runtime {
    pub(crate) fn save_session(&mut self) -> Result<(), OsError> {
        let windows = self.windows.iter();
        let session = Session {
            theme: self.theme.clone(),
            default_theme: DEFAULT_THEME.into(),
            position: Some(self.history.position()),
            last_seq: self.last_seq(),
            bar: self.bar.as_ref().map(|bar| bar.snapshot()),
            windows: windows
                .filter(|it| it.trial.is_none() && !self.is_visit(&it.id))
                .map(Window::save)
                .collect(),
            trials: self.trials(),
            spaces: self.spaces.iter().filter(|space| space.host.is_none()).cloned().collect(),
            in_space: self.current_space().filter(|it| it.host.is_none()).map(|it| it.id.clone()),
        };
        self.store.set_value(SESSION, &serde_json::to_value(session)?)?;
        self.save_memories();
        Ok(())
    }

    /// Without a session, or with one from an incompatible version, the desktop starts empty.
    pub(crate) fn restore_session(&mut self) -> Result<(), OsError> {
        let saved = self.store.value(SESSION)?;
        let session: Session =
            saved.and_then(|value| serde_json::from_value(value).ok()).unwrap_or_default();

        let theme_exists = self.themes.iter().any(|(id, _)| *id == session.theme);
        let keeps = theme_exists && !self.is_old_default(&session)?;
        self.theme = if keeps { session.theme } else { DEFAULT_THEME.into() };
        self.history = History::load(self.store.as_ref(), session.position)?;
        let recent = session.last_seq.saturating_sub(RECENT_EVENTS as u64);
        self.events = self.store.events_since(recent)?.into();
        while self.events.len() > RECENT_EVENTS {
            self.events.pop_front();
        }
        // A taskbar that can't read its old state must not stop the rest.
        if let (Some(bar), Some(state)) = (&mut self.bar, &session.bar) {
            let _ = bar.restore(state);
        }
        for trial in session.trials {
            self.store.remove_timers_of(&trial)?;
        }
        for saved in session.windows {
            let window = self.restore_window(saved);
            self.windows.add(window);
        }
        self.spaces = session.spaces;
        self.go_to(session.in_space);
        Ok(())
    }

    /// If the theme is there only because an earlier version started with it. Then the new default
    /// takes its place, and a theme that somebody chose stays.
    fn is_old_default(&self, session: &Session) -> Result<bool, OsError> {
        if session.default_theme == DEFAULT_THEME || session.theme != session.default_theme {
            return Ok(false);
        }
        let events = self.store.events_since(0)?;
        Ok(!events.iter().any(|event| event.message.msg_type == "os.theme"))
    }

    /// Closes a window and remembers it, so that undo can open it again. A trial is just over.
    pub(crate) fn close(&mut self, id: &str, by: &Author) -> Result<(), OsError> {
        let actor = &by.actor;
        let window = self.windows.find_mut(id)?;
        let is_trial = window.trial.is_some();
        if matches!(actor, Actor::Agent(_)) && (window.source.is_none() || is_trial) {
            return Err(OsError::Denied(format!(
                "an agent can only close the apps that it made. `{id}` belongs to the person, so \
                 ask them to close it"
            )));
        }
        let has_to_know = window.wants(CLOSING) && !window.is_closing;
        if has_to_know && !self.is_ready_to_close(id, actor)? {
            return Ok(());
        }
        if self.visit(id).is_some_and(|visit| visit.is_space()) {
            // The host decides what is in a workspace.
            self.windows.find_mut(id)?.place.minimized = true;
            return Ok(());
        }
        if is_trial || self.is_visit(id) {
            return self.remove_window(id);
        }
        if self.windows.find_mut(id)?.closes_for.is_none() {
            let has_busy_part = self.put_parts_away(id);
            let window = self.windows.find_mut(id)?;
            if window.app.is_saving() || has_busy_part {
                window.closes_for = Some(by.clone());
                return Ok(());
            }
        }
        // First, so that undo brings back the main window before them.
        for view in self.views_of(id) {
            self.close(&view, by)?;
        }
        let window = self.windows.find_mut(id)?;
        let (label, saved) = (closed_label(window.app.title()), window.save());
        let (is_made, app_id, shows) =
            (window.source.is_some(), window.app_id.clone(), window.app.snapshot());
        // Closing History after a look at the past must not end the undone future.
        let is_worth_a_step = !self.history.keeps_future() || is_made || {
            let fresh = self.open_installed(&app_id);
            fresh.map_or(true, |(fresh, _)| fresh.snapshot() != shows)
        };
        if is_worth_a_step {
            self.check_moment(actor)?;
        }
        let timers = self.store.timers_of(id)?;
        self.remove_window(id)?;
        if is_worth_a_step {
            let closed = ChangeKind::WindowClosed { window: saved, timers };
            self.record(self.last_seq(), by, id, label, closed)?;
        }
        Ok(())
    }

    /// Lets the app do what it still has to do, such as saving a text. What the app writes is part
    /// of its last change. Returns false when the window is gone already, or has to stay because
    /// the person must answer a question first.
    fn is_ready_to_close(&mut self, id: &str, actor: &Actor) -> Result<bool, OsError> {
        let questions = self.questions.len();
        self.windows.find_mut(id)?.is_closing = true;
        // An app that fails now must not keep its window open.
        let _ = self.finish_now(Message::new(actor.clone(), id, CLOSING, json!({})));
        let is_asking = self.questions.len() > questions;
        let Some(window) = self.windows.get_mut(id) else { return Ok(false) };
        window.is_closing = false;
        Ok(!is_asking)
    }

    /// Closes a window that waited until its app had saved everything.
    pub(crate) fn close_when_saved(&mut self, id: &str) -> Result<(), OsError> {
        let id = self.window_around(id).unwrap_or(id).to_string();
        let window = self.windows.get(&id).filter(|window| !window.app.is_saving());
        match window.and_then(|window| window.closes_for.clone()) {
            Some(_) if self.has_busy_part(&id) => Ok(()),
            Some(by) => self.close(&id, &by),
            None => Ok(()),
        }
    }

    /// Takes a window from the desktop, with everything that waits for it.
    pub(crate) fn remove_window(&mut self, id: &str) -> Result<(), OsError> {
        for other in [self.views_of(id), self.parts_of(id)].concat() {
            self.remove_window(&other)?;
        }
        if let Err(error) = self.save_memory(id) {
            self.show_error("", error.to_string());
        }
        self.windows.close(id)?;
        self.end_invites_of(id);
        self.end_visit(id);
        self.close_page(id);
        self.close_chats(id);
        self.stop_programs(id);
        self.stop_computing(id);
        self.refused.remove(id);
        self.questions.retain(|question| {
            question.request.ticket.is_some() || question.request.window_id != id
        });
        self.forget_window(id);
        self.forget_work_in(id, true);
        self.forget_notice(id);
        self.forget_timer_words(id);
        self.put_documents_away(id);
        self.store.remove_timers_of(id)
    }

    /// Undo of closing a window, or redo of opening it.
    pub(crate) fn reopen(&mut self, saved: SavedWindow, timers: &[Timer]) -> Result<(), OsError> {
        let mut window = self.restore_window(saved);
        // Meanwhile a newer window may keep what the app remembers.
        window.memory = window.memory.filter(|app| self.window_with_memory(app).is_none());
        let id = window.id.clone();
        self.windows.add(window);
        self.place_in_spaces();
        self.announce_opened_window(&id);
        // The desktop may be smaller than it was then.
        self.windows.set_area(self.windows.area());
        for timer in timers {
            self.add_timer(timer.due_ms, &timer.message)?;
        }
        Ok(())
    }

    /// When the app can't start or can't read its old state, a stand-in keeps its place.
    fn restore_window(&self, saved: SavedWindow) -> Window {
        let app = match &saved.source {
            Some(source) => (self.from_source)(&saved.app_id, source),
            None => self.registry.open(&saved.app_id),
        };
        let view = saved.view_of.as_ref().and_then(|it| it.name.as_deref());
        let app = app.and_then(|mut app| {
            app.restore(&saved.state)?;
            view.map_or(Ok(()), |name| app.view_as(name))?;
            Ok(app)
        });
        let app = app.unwrap_or_else(|problem| Box::new(StandIn::new(&saved, &problem)));
        Window {
            id: saved.id,
            app,
            app_id: saved.app_id,
            source: saved.source,
            trial: None,
            place: saved.place,
            error: saved.error,
            is_closing: false,
            closes_for: None,
            history_seen: 0,
            memory: saved.memory,
            view_of: saved.view_of,
            part_of: None,
            screen: None,
            home: None,
            is_away: false,
        }
    }
}

impl Window {
    pub fn save(&self) -> SavedWindow {
        SavedWindow {
            id: self.id.clone(),
            app_id: self.app_id.clone(),
            source: self.source.clone(),
            memory: self.memory.clone(),
            view_of: self.view_of.clone(),
            // Another screen is over at the next start.
            place: self.home.unwrap_or(self.place),
            // It can have the private words too.
            error: self.error.clone().filter(|_| !self.app.is_private()),
            state: AppState { model: self.app.keeps(), patches: self.app.snapshot().patches },
        }
    }
}

#[cfg(test)]
mod tests {
    use os_core::EventStore;
    use serde_json::json;

    use super::SESSION;
    use crate::runtime::test_app::{SharedStore, TestDesk};

    /// The theme after an update from a version that had shadcn as its default, and didn't say so.
    fn theme_after_update(chosen: Option<&str>) -> String {
        let mut store = SharedStore::default();
        let mut desk = TestDesk::with_store(Box::new(store.clone()));
        if let Some(id) = chosen {
            desk.person("desktop", "os.theme", json!({ "id": id }));
        }
        drop(desk);
        let mut session = store.value(SESSION).unwrap().unwrap();
        session["theme"] = json!(chosen.unwrap_or("shadcn"));
        session.as_object_mut().unwrap().remove("default_theme");
        store.set_value(SESSION, &session).unwrap();
        TestDesk::with_store(Box::new(store)).os.theme().to_string()
    }

    #[test]
    fn a_new_default_theme_replaces_only_the_old_default() {
        assert_eq!(theme_after_update(None), "upstream");
        assert_eq!(theme_after_update(Some("win95")), "win95");
        assert_eq!(theme_after_update(Some("shadcn")), "shadcn", "somebody chose it");
    }

    #[test]
    fn the_old_default_can_be_chosen_afterwards() {
        let store = SharedStore::default();
        let mut desk = TestDesk::with_store(Box::new(store.clone()));
        assert_eq!(desk.os.theme(), "upstream");
        desk.person("desktop", "os.theme", json!({ "id": "shadcn" }));
        drop(desk);
        assert_eq!(TestDesk::with_store(Box::new(store)).os.theme(), "shadcn");
    }
}
