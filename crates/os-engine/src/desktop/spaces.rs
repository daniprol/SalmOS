//! Workspaces: windows that belong together, are on the screen together and can be shared together.
//!
//! [`Space::windows`] is the only place that says where a window belongs. It also keeps the ids of closed
//! windows, so that undo opens one where it was. Windows about the whole computer, such as Settings, belong
//! to none: they are on the screen everywhere, and nobody else ever gets them. The files of a workspace are in
//! a folder of its own, see [`crate::effects::space_files`].

use os_core::{Message, OsError, People, Space, tr, tr_with};
use serde_json::json;

use super::{Window, text};
use crate::apps::{BROWSER_ID, OUTPUT_ID, TALK_ID, TERMINAL_ID, needs_one_window};
use crate::history::Author;
use crate::runtime::Runtime;
use crate::visits::JOINED;

/// What the ids of workspaces begin with. No window has such an id, so a message can name either.
const SPACE: &str = "space:";
/// The folder with a folder for each workspace.
const FOLDER: &str = "Workspaces";
const MAX_NAME: usize = 40;
/// Apps with the whole computer or the person's websites behind them, besides [`needs_one_window`].
const PERSONAL: [&str; 4] = [TERMINAL_ID, BROWSER_ID, OUTPUT_ID, JOINED];

/// The folder with the files of a workspace. `None` when it is on another computer.
pub(crate) fn folder_of(space: &Space) -> Option<String> {
    space.host.is_none().then(|| format!("{FOLDER}/{}", space.name))
}

/// The name of what an app remembers in this workspace. No app has an `@` in its id.
pub(crate) fn memory_in(space: Option<&Space>, app_id: &str) -> String {
    space.map_or_else(|| app_id.into(), |space| format!("{app_id}@{}", space.name))
}

impl Runtime {
    /// The workspace that a window belongs to. A part of a window sees the same files as the window around it.
    pub(crate) fn space_of(&self, window_id: &str) -> Option<&Space> {
        let window_id = self.window_around(window_id).unwrap_or(window_id);
        self.spaces.iter().find(|space| space.windows.iter().any(|id| id == window_id))
    }

    pub(crate) fn space(&self, id: &str) -> Option<&Space> {
        self.spaces.iter().find(|space| space.id == id)
    }

    /// The workspace that is on the screen. `None` for the person's own desktop.
    pub(crate) fn current_space(&self) -> Option<&Space> {
        self.space(self.in_space.as_deref()?)
    }

    /// With who is there now, for the taskbar and the app People.
    pub(super) fn spaces_with_people(&self) -> Vec<Space> {
        let people = |space: &Space| match space.host {
            Some(_) => self.people_at(&space.id),
            None => {
                let is_here =
                    |id: &Option<String>| id.as_ref().is_some_and(|id| space.windows.contains(id));
                let guests = self.guests.iter().filter(|(_, window)| is_here(window));
                guests.map(|(name, window)| (name.clone(), window.clone())).collect::<People>()
            }
        };
        self.spaces.iter().map(|it| Space { people: people(it), ..it.clone() }).collect()
    }

    /// `os.new_space`: makes a workspace with its folder and its talk, and goes there.
    pub(super) fn new_space(&mut self, message: &Message) -> Result<(), OsError> {
        let name = message.text("name").or_else(|| message.text("value")).unwrap_or_default();
        let id = self.make_space(name.trim())?;
        self.go_to(Some(id.clone()));
        self.open_talk(&id, message)
    }

    pub(super) fn make_space(&mut self, name: &str) -> Result<String, OsError> {
        if name.is_empty() || clean_name(name) != name {
            let words = tr("A workspace needs a short name without signs such as /");
            return Err(OsError::Invalid(words.into()));
        }
        if self.has_space(name) {
            let text = tr_with("There is a workspace {name} already", &[("name", &name)]);
            return Err(OsError::Invalid(text));
        }
        let id = format!("{SPACE}{name}");
        let space = Space { id: id.clone(), name: name.into(), ..Space::default() };
        // It is there already when there was a workspace with this name before.
        if let Some(folder) = folder_of(&space).filter(|folder| !self.workspace.exists(folder)) {
            self.workspace.make_folder(&folder)?;
        }
        self.spaces.push(space);
        Ok(id)
    }

    fn has_space(&self, name: &str) -> bool {
        let is_it = |space: &Space| {
            space.host.is_none() && space.name.to_lowercase() == name.to_lowercase()
        };
        self.spaces.iter().any(is_it)
    }

    /// Whether neither a workspace nor the folder of an old one has this name.
    pub(super) fn is_free_name(&self, name: &str) -> bool {
        !self.has_space(name) && !self.workspace.exists(&format!("{FOLDER}/{name}"))
    }

    /// The window where everybody in the workspace on the screen writes to each other.
    pub(super) fn open_talk(&mut self, id: &str, message: &Message) -> Result<(), OsError> {
        let first = json!({ "msg_type": "in", "payload": { "space": id } });
        let talk = json!({ "app": TALK_ID, "message": first });
        let by = Author { actor: message.actor.clone(), run: None };
        self.open(&Message { payload: talk, ..message.clone() }, &by)
    }

    /// `os.go_space`: shows a workspace, or the person's own desktop.
    pub(super) fn go_space(&mut self, message: &Message) -> Result<(), OsError> {
        let id = message.text("id").or_else(|| message.text("arg"));
        if let Some(id) = id
            && self.space(id).is_none()
        {
            return Err(OsError::Invalid(format!("there is no workspace `{id}`")));
        }
        self.go_to(id.map(String::from));
        Ok(())
    }

    pub(crate) fn go_to(&mut self, space: Option<String>) {
        self.in_space = space;
        self.place_in_spaces();
    }

    /// Says for every window whether it is on the screen now. After every change of the workspaces.
    pub(crate) fn place_in_spaces(&mut self) {
        let here = self.in_space.as_deref();
        for window in self.windows.iter_mut() {
            let space = self.spaces.iter().find(|space| space.windows.contains(&window.id));
            let is_everywhere = space.is_none() && is_personal(window);
            window.is_away = !is_everywhere && space.map(|space| space.id.as_str()) != here;
        }
        self.version += 1;
    }

    /// A new window belongs to what is on the screen now. Only the other computer can put something into a
    /// workspace over there, so from such a one the person comes back to their own desktop.
    pub(super) fn put_in_space(&mut self, window_id: &str) {
        // An older window may have had this id.
        self.leave_space(window_id);
        let is_personal = self.windows.get(window_id).is_none_or(is_personal);
        let here = self.spaces.iter_mut().find(|it| Some(&it.id) == self.in_space.as_ref());
        match here.filter(|_| !is_personal) {
            Some(space) if space.host.is_none() => space.windows.push(window_id.into()),
            Some(_) => self.in_space = None,
            None => {}
        }
        self.place_in_spaces();
    }

    /// Takes a window out of its workspace.
    pub(crate) fn leave_space(&mut self, window_id: &str) {
        for space in &mut self.spaces {
            space.windows.retain(|id| id != window_id);
        }
        self.place_in_spaces();
    }

    /// `os.remove_space`: closes its windows, and nobody else has it any more. Its folder stays, and undo
    /// opens the windows on the person's desktop. A workspace of somebody else is only left.
    pub(super) fn remove_space(&mut self, message: &Message, by: &Author) -> Result<(), OsError> {
        let id = text(message, "id")?.to_string();
        let space = self.space(&id).cloned();
        let space =
            space.ok_or_else(|| OsError::Invalid(format!("there is no workspace `{id}`")))?;
        self.end_visit_of_space(&id);
        // Before its windows close: they go to the desktop when they come back.
        self.spaces.retain(|space| space.id != id);
        self.end_invites_of(&id);
        for window in space.windows {
            if self.windows.get(&window).is_none() {
                continue;
            }
            match space.host {
                Some(_) => self.remove_window(&window)?,
                None => self.close(&window, by)?,
            }
        }
        let here = self.in_space.take().filter(|here| *here != id);
        self.go_to(here);
        Ok(())
    }
}

/// Whether a window is about the person or their computer, and not about what they do with others.
fn is_personal(window: &Window) -> bool {
    window.trial.is_some() || window.source.is_none() && is_personal_app(&window.app_id)
}

pub(super) fn is_personal_app(app_id: &str) -> bool {
    needs_one_window(app_id) || PERSONAL.contains(&app_id)
}

/// A name that also works for a folder, on every system.
pub(super) fn clean_name(name: &str) -> String {
    let is_wrong = |c: char| c.is_control() || r#"/\:*?"<>|"#.contains(c);
    let name: String = name.chars().map(|c| if is_wrong(c) { ' ' } else { c }).collect();
    let short: String =
        name.trim_matches(|c| c == '.' || c == ' ').chars().take(MAX_NAME).collect();
    let short = short.trim_end_matches(['.', ' ']);
    if short.is_empty() { tr("Workspace").into() } else { short.into() }
}
