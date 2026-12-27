//! The app drawer: apps that an agent made and that the person kept, or got from somebody else.
//!
//! They stay an agent's code wherever they come from. They run in the same sandbox, with
//! [`crate::desktop::Window::source`] set, so the person is asked like for every app of an agent.
//! Only the person at this computer can change what is in the drawer, and each change is a step in
//! the history.
//!
//! The files are outside of the workspace, where no app and no agent can reach them.

pub(crate) mod memory;
mod shelf;
#[cfg(test)]
mod tests;

use os_core::{
    Capability, ChangeKind, Command, May, Message, OsError, SavedApp, Source, tr, tr_with,
};

use crate::desktop::{Window, check_view, is_reserved, text};
use crate::effects::Request;
use crate::lua::pin::pin;
use crate::origin::{add_all, carried};
use crate::runtime::Runtime;
pub use memory::Memory;
pub use shelf::Shelf;
use shelf::one_file;
pub(crate) use shelf::{is_safe, read, slug, with_tags};

/// Where exported apps go in the workspace.
const EXPORTS: &str = "apps";
/// How many letters the id of an app has, at most.
pub(crate) const MAX_ID: usize = 40;

impl Runtime {
    /// `os.save_app`: keeps the app of a window as it is now, with everything that was changed in it.
    /// An app that came from the drawer is replaced there.
    pub(crate) fn save_app(&mut self, message: &Message) -> Result<(), OsError> {
        self.refuse_trial(&message.window_id)?;
        let window = self.windows.find_mut(&message.window_id)?;
        let (title, app_id) = (window.app.title().to_string(), window.app_id.clone());
        let Some(source) = window.source.clone() else {
            return Err(OsError::Invalid(tr_with(
                "{title} is installed already. The drawer is for apps that the agent made",
                &[("title", &title)],
            )));
        };
        let source = read(&source).1;
        let (patches, may) = (window.app.snapshot().patches, May::of(window.app.as_ref()));
        let code = one_file(source, &patches, &may);
        let earlier = (0..=patches.len())
            .rev()
            .map(|count| one_file(source, &patches[..count], &may))
            .find_map(|code| self.drawer.with_code(&code));
        let id = earlier.map_or_else(|| self.free_app_id(&app_id), String::from);
        let tags = self.drawer.text(&id).map(|text| read(text).0).unwrap_or_default();
        let (_, new) = self.check_app(&id, &code)?;
        if !new.is_in(&may) {
            return Err(OsError::Invalid(
                tr("a change wants to give the app new capabilities").into(),
            ));
        }
        self.mark_kept(&message.window_id, &id);
        self.put_in_drawer(
            message,
            &id,
            Some(with_tags(&tags, &code)),
            tr_with("Saved {title}", &[("title", &title)]),
        )?;
        self.begin_memory(&message.window_id, &id);
        Ok(())
    }

    /// `os.import_app`: keeps an app that the person has looked at. The message carries the code
    /// itself, because a file could be another one by now. It never gets more abilities than it has now,
    /// and it is somebody else's text for an agent: `foreign` says from where.
    pub(crate) fn import_app(&mut self, message: &Message) -> Result<(), OsError> {
        let (name, source) = (text(message, "name")?, text(message, "source")?);
        // Some editors on Windows begin a file with this letter that nobody sees.
        let (tags, code) = read(source.trim_start_matches('\u{feff}'));
        if let Some(id) = self.drawer.with_shared_code(code) {
            return Err(OsError::Invalid(tr_with(
                "the drawer has this app already, as `{id}`",
                &[("id", &id)],
            )));
        }
        let id = self.free_app_id(name);
        let (title, may) = self.check_app(&id, code)?;
        let text = with_tags(&tags, &pin(code, &may));
        self.put_in_drawer(
            message,
            &id,
            Some(text),
            tr_with("Imported {title}", &[("title", &title)]),
        )?;
        let mut sources = carried(&message.payload);
        if sources.is_empty() {
            sources.push(Source::File { path: format!("{name}.lua") });
        }
        for source in sources.clone() {
            if let Source::File { path } = source {
                // It may have come from a website before.
                add_all(&mut sources, self.foreign_file(&path));
            }
        }
        self.mark_app(&id, &sources);
        // The history has its code from now on.
        self.mark_reports();
        Ok(())
    }

    /// `os.tag_app`: gives an app other tags.
    pub(crate) fn tag_app(&mut self, message: &Message) -> Result<(), OsError> {
        let (id, title) = self.saved_app(message)?;
        let tags = message.text("tags").unwrap_or_default();
        let new = self.drawer.code(&id).map(|code| with_tags(tags, code));
        if new.as_deref() == self.drawer.text(&id) {
            return Ok(());
        }
        self.put_in_drawer(message, &id, new, tr_with("Tagged {title}", &[("title", &title)]))
    }

    /// `os.remove_app`: takes an app out of the drawer. Its open windows stay.
    pub(crate) fn remove_app(&mut self, message: &Message) -> Result<(), OsError> {
        let (id, title) = self.saved_app(message)?;
        self.put_in_drawer(message, &id, None, tr_with("Removed {title}", &[("title", &title)]))
    }

    /// `os.export_app`: writes the file of an app to the workspace, as if the window had done it. What it
    /// may do is at the top.
    pub(crate) fn export_app(&mut self, message: &Message) -> Result<(), OsError> {
        let (id, _) = self.saved_app(message)?;
        let (tags, code) = read(self.drawer.text(&id).unwrap_or_default());
        let content = match self.check_app(&id, code) {
            Ok((_, may)) => with_tags(&tags, &pin(code, &may)),
            // Somebody else may be able to repair it.
            Err(_) => with_tags(&tags, code),
        };
        let path = format!("{EXPORTS}/{id}.lua");
        self.mark_exported(&id, &path);
        self.submit(
            Request {
                actor: message.actor.clone(),
                window_id: message.window_id.clone(),
                command: Command::WriteFile { path, content },
                code_was_patched: false,
                step: None,
                ticket: None,
            },
            &[Capability::FsWrite],
        );
        Ok(())
    }

    /// The code of a saved app that `os.open` names. An installed app with the same name wins.
    pub(crate) fn saved_code(&self, app_id: &str) -> Option<String> {
        let code = self.drawer.code(app_id).filter(|_| !self.registry.has(app_id));
        code.map(String::from)
    }

    pub(crate) fn saved_apps(&self) -> Vec<SavedApp> {
        let apps = self.drawer.apps().cloned();
        apps.map(|app| SavedApp { foreign: self.marks.of_app(&app.info.id), ..app }).collect()
    }

    /// Everything that `os.open` can open, for the agent.
    pub(crate) fn app_ids(&self) -> Vec<String> {
        let installed = self.registry.infos().into_iter().map(|app| app.id);
        installed.chain(self.drawer.apps().map(|app| app.info.id.clone())).collect()
    }

    /// Whether the window has an app of an agent that the drawer doesn't have like this. The app of a
    /// trial is kept as a build.
    pub(crate) fn is_unsaved(&self, window: &Window) -> bool {
        let source = window.source.as_ref().filter(|_| window.trial.is_none());
        source.is_some_and(|source| self.saved_as(source, window).is_none())
    }

    /// The app in the drawer that is exactly the one of the window, with everything that was changed.
    fn saved_as(&self, source: &str, window: &Window) -> Option<&str> {
        let patches = window.app.snapshot().patches;
        self.drawer.with_code(&one_file(read(source).1, &patches, &May::of(window.app.as_ref())))
    }

    /// The id and the title of the app that a message names.
    fn saved_app(&self, message: &Message) -> Result<(String, String), OsError> {
        let id = text(message, "app")?;
        let app = self.drawer.apps().find(|app| app.info.id == id);
        let app = app.ok_or_else(|| OsError::UnknownApp(id.into()))?;
        Ok((app.info.id.clone(), app.info.title.clone()))
    }

    /// Starts the app once, so that only what works gets into the drawer. Returns its title and
    /// what it may do.
    pub(crate) fn check_app(&self, id: &str, code: &str) -> Result<(String, May), OsError> {
        let app = (self.from_source)(id, code)?;
        check_view(&app.view(), id, &app.capabilities(), true)?;
        Ok((app.title().into(), May::of(app.as_ref())))
    }

    /// An id that no app has, and that none had whose data are still there. The one of a build is
    /// not free either while the build is there: undo takes its app out of the drawer, and then the
    /// person can install it again.
    pub(crate) fn free_app_id(&self, name: &str) -> String {
        let id = slug(name, MAX_ID);
        let is_built =
            |id: &String| self.builds.iter().any(|it| it.build.replaces.as_ref() == Some(id));
        let is_free = |id: &String| {
            !is_reserved(id)
                && !self.registry.has(id)
                && self.drawer.is_free(id)
                && !self.memory.has(id)
                && !is_built(id)
        };
        let numbered = (2..).map(|number| format!("{id}-{number}"));
        std::iter::once(id.clone()).chain(numbered).find(is_free).unwrap_or(id)
    }

    pub(crate) fn put_in_drawer(
        &mut self,
        message: &Message,
        id: &str,
        after: Option<String>,
        label: String,
    ) -> Result<(), OsError> {
        let before = self.drawer.text(id).map(String::from);
        self.drawer.put(id, after.as_deref())?;
        let kind = ChangeKind::DrawerChanged { app: id.into(), before, after };
        self.record(self.last_seq(), &message.actor.clone().into(), &message.window_id, label, kind)
    }
}
