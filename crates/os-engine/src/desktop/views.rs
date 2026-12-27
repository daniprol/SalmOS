//! A second window on the same live app, which can draw it differently: a board beside the table.
//!
//! The main window keeps the model, its history and what it remembers. The second one has an app of its
//! own only to draw that model. What people do there goes to the main window. When an agent changed the
//! code of the second one, its own `update` answers instead, and the main window gets the new model.
//! So such code can add a button, but never a second truth.

use os_core::{
    ASK_VIEW, AppState, CARD, IconName, MenuItem, Message, OsError, ViewOf, WindowSign,
    to_translate, tr, tr_with, translation,
};

use super::Window;
use crate::runtime::Runtime;

impl Window {
    /// How the second window calls itself after the title of the app.
    pub fn name_of_view(&self) -> Option<&str> {
        let view = self.view_of.as_ref()?;
        let name = view.name.as_deref().unwrap_or(to_translate("another view"));
        Some(translation(name).unwrap_or(name))
    }

    pub fn title(&self) -> String {
        match self.name_of_view() {
            Some(name) => format!("{} · {name}", self.app.title()),
            None => self.app.title().into(),
        }
    }

    /// Whether an agent changed this view, and not only the app in the main window.
    fn has_own_code(&self) -> bool {
        self.view_of.as_ref().is_some_and(|view| view.patches != self.app.snapshot().patches)
    }
}

impl Runtime {
    /// The main window of a second view.
    pub(crate) fn main_of(&self, id: &str) -> Option<String> {
        let main = &self.windows.get(id)?.view_of.as_ref()?.window;
        self.windows.get(main).map(|window| window.id.clone())
    }

    pub(crate) fn views_of(&self, id: &str) -> Vec<String> {
        let is_view =
            |window: &&Window| window.view_of.as_ref().is_some_and(|view| view.window == id);
        self.windows.iter().filter(is_view).map(|window| window.id.clone()).collect()
    }

    /// Whether code of an agent in a second view can change the model of this window.
    pub(crate) fn has_own_view(&self, id: &str) -> bool {
        let views = self.views_of(id);
        views.iter().any(|view| self.windows.get(view).is_some_and(Window::has_own_code))
    }

    /// The window whose app answers a message to this one.
    pub(crate) fn who_hears(&self, id: &str) -> String {
        let main = self.main_of(id);
        main.filter(|_| !self.windows.get(id).is_some_and(Window::has_own_code))
            .unwrap_or(id.into())
    }

    /// `os.view`.
    pub(super) fn open_view(&mut self, message: &Message) -> Result<(), OsError> {
        let name = message.text("name").or_else(|| message.text("arg"));
        // A view of a view is one of the main window too.
        let main = self.main_of(&message.window_id).unwrap_or(message.window_id.clone());
        let window = self.windows.find_mut(&main)?;
        if window.app.views().is_none() || window.trial.is_some() {
            return Err(OsError::Invalid("this app can't have a second view".into()));
        }
        let (app_id, source) = (window.app_id.clone(), window.source.clone());
        let state = window.app.snapshot();
        let mut app = match &source {
            Some(source) => (self.from_source)(&app_id, source)?,
            None => self.registry.open(&app_id)?,
        };
        app.restore(&state)?;
        if let Some(name) = name {
            app.view_as(name)?;
        }
        // It belongs to where the main window is.
        let here = self.in_space.clone();
        self.go_to(self.space_of(&main).map(|space| space.id.clone()));
        let id = self.open_window(&app_id, app, source);
        self.go_to(here);
        self.windows.find_mut(&id)?.view_of =
            Some(ViewOf { window: main, name: name.map(String::from), patches: state.patches });
        Ok(())
    }

    pub(super) fn follow_main_windows(&mut self) {
        let views = self.windows.iter().filter(|window| window.view_of.is_some());
        let ids: Vec<String> = views.map(|window| window.id.clone()).collect();
        ids.iter().for_each(|id| self.follow_main(id));
    }

    /// Gives a second view what the main window has now.
    pub(crate) fn follow_main(&mut self, id: &str) {
        let main = self.main_of(id).and_then(|main| self.windows.get(&main));
        let Some(mut state) = main.map(|main| main.app.snapshot()) else { return };
        let Some(window) = self.windows.get_mut(id) else { return };
        let is_changed = window.has_own_code();
        let old = window.app.snapshot();
        let Some(view) = &mut window.view_of else { return };
        if is_changed {
            state.patches = old.patches.clone();
        } else {
            view.patches = state.patches.clone();
        }
        if state == old {
            return;
        }
        match window.app.restore(&state) {
            Ok(()) => self.windows.grow(id),
            Err(error) => window.error = Some(error.to_string()),
        }
    }

    /// The main window gets the model that a second view with code of its own has made.
    pub(crate) fn give_to_main(&mut self, id: &str) -> Result<(), OsError> {
        let Some(main) = self.main_of(id) else { return Ok(()) };
        let model = self.app_mut(id)?.snapshot().model;
        let app = self.app_mut(&main)?;
        let patches = app.snapshot().patches;
        app.restore(&AppState { model, patches })
    }

    /// The items about views in the menu of a title.
    pub(super) fn view_items(&self, window: &Window) -> Vec<MenuItem> {
        let views = window.app.views().filter(|_| window.trial.is_none());
        let Some(views) = views else { return Vec::new() };
        let mut items: Vec<MenuItem> = views
            .iter()
            // That one is for a talk.
            .filter(|name| *name != CARD)
            .map(|name| {
                let shown = translation(name).unwrap_or(name);
                let label = tr_with("Open the view {name}", &[("name", &shown)]);
                MenuItem::new(format!("os.view:{name}"), &label, IconName::Apps)
            })
            .collect();
        if items.is_empty() {
            items.push(MenuItem::new("os.view", tr("Open another view"), IconName::Apps));
        }
        if self.has_agent() {
            items.push(MenuItem::new(ASK_VIEW, tr("Ask the agent for a view…"), IconName::Agent));
        }
        items
    }

    pub(super) fn view_sign(&self, id: &str) -> Option<WindowSign> {
        let main = self.main_of(id)?;
        let title = self.app(&main)?.title();
        Some(WindowSign {
            icon: IconName::Apps,
            text: tr_with("Another view of {title}. The data is the same", &[("title", &title)]),
            links: Vec::new(),
        })
    }
}

#[cfg(test)]
#[path = "views_tests.rs"]
mod tests;
