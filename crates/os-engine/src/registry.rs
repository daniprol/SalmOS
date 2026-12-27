//! Which apps exist and how to start them.

use std::rc::Rc;

use os_core::{App, AppInfo, OsError, translation};

use crate::wall::walled;

/// Starts a new copy of an app.
pub type AppFactory = Box<dyn Fn() -> Result<Box<dyn App>, OsError>>;

/// The installed apps, in the order of their desktop icons.
#[derive(Default)]
pub struct Registry {
    entries: Vec<Entry>,
}

struct Entry {
    info: AppInfo,
    factory: Rc<dyn Fn() -> Result<Box<dyn App>, OsError>>,
    hidden: bool,
}

impl Registry {
    pub fn new() -> Self {
        Registry::default()
    }

    /// Installs an app. The same id replaces the earlier app. A hidden app has no desktop icon,
    /// but it can still be opened by name.
    pub fn add(&mut self, info: AppInfo, factory: AppFactory, hidden: bool) {
        let entry = Entry { info, factory: Rc::from(factory), hidden };
        match self.entries.iter_mut().find(|known| known.info.id == entry.info.id) {
            Some(known) => *known = entry,
            None => self.entries.push(entry),
        }
    }

    /// Takes an app away, where the computer has nothing that it could work with.
    pub fn remove(&mut self, id: &str) {
        self.entries.retain(|entry| entry.info.id != id);
    }

    pub fn has(&self, id: &str) -> bool {
        self.entries.iter().any(|entry| entry.info.id == id)
    }

    /// Starts the app called `id`, with a wall around it.
    pub fn open(&self, id: &str) -> Result<Box<dyn App>, OsError> {
        let entry = self.entries.iter().find(|entry| entry.info.id == id);
        walled(entry.ok_or_else(|| OsError::UnknownApp(id.into()))?.factory.clone())
    }

    /// The apps a person can choose from: all but the hidden ones. Those of SalmOS have a title in the
    /// language of the person.
    pub fn infos(&self) -> Vec<AppInfo> {
        let info = |entry: &Entry| {
            let AppInfo { id, title, icon, has_card } = entry.info.clone();
            let title = translation(&title).map_or(title, String::from);
            AppInfo { id, title, icon, has_card }
        };
        self.entries.iter().filter(|entry| !entry.hidden).map(info).collect()
    }
}
