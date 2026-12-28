//! The keyboard shortcuts: every action that can have keys, the usual keys, and what the person changed.
//!
//! This is the only list. The keyboard, the settings, the list of all shortcuts, the hints on the
//! screen and the docs all come from [`ACTIONS`] and [`TEXT_KEYS`].
//!
//! Besides the actions in the list there are `open:<app>`, which opens any app, and `ask:<request>`,
//! which gives the agent a request that the person saved, as if they had typed it.

mod keys;
#[cfg(test)]
mod tests;

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::error::OsError;
use crate::language::{to_translate, tr, tr_with};
pub use keys::Keys;

/// What the person changed: the keys of an action, separated by spaces. An empty text means that it
/// has none.
pub type ChangedKeys = BTreeMap<String, String>;

pub const OPEN: &str = "open:";
pub const ASK: &str = "ask:";
/// The longest request that can have a shortcut.
const MAX_REQUEST: usize = 1000;

/// An input method for other scripts may take the first one, and so the second is there. On a Mac both Cmd and
/// Ctrl with the space bar belong to the system.
const SUGGEST_KEYS: &str =
    if cfg!(target_os = "macos") { "ctrl+shift+space" } else { "ctrl+space ctrl+shift+space" };

/// Something that can have keys.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Action {
    pub id: &'static str,
    /// For people, in English.
    pub name: &'static str,
    pub group: Group,
    /// The usual keys. A window manager may take some before SalmOS sees them, such as Alt+Tab, so
    /// those have others too.
    pub keys: &'static str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Group {
    Windows,
    Agent,
    Apps,
    Editing,
}

impl Group {
    pub fn name(self) -> &'static str {
        match self {
            Group::Windows => tr("Windows"),
            Group::Agent => tr("Agent"),
            Group::Apps => tr("Apps"),
            Group::Editing => tr("Editing"),
        }
    }
}

const fn action(id: &'static str, name: &'static str, group: Group, keys: &'static str) -> Action {
    Action { id, name, group, keys }
}

pub const ACTIONS: [Action; 26] = {
    use Group::{Agent, Apps, Editing, Windows};
    [
        action("switch", to_translate("Switch windows"), Windows, "alt+tab ctrl+tab f6"),
        action(
            "switch_back",
            to_translate("Switch windows, backwards"),
            Windows,
            "alt+shift+tab ctrl+shift+tab",
        ),
        action("left", to_translate("Window to the left half"), Windows, "alt+left"),
        action("right", to_translate("Window to the right half"), Windows, "alt+right"),
        action("fill", to_translate("Fill the desktop, or go back"), Windows, "alt+up"),
        action("minimize", to_translate("Minimize the window"), Windows, "alt+down"),
        action("close", to_translate("Close the window"), Windows, "ctrl+w"),
        action(
            "show_desktop",
            to_translate("Show the desktop, or go back"),
            Windows,
            "ctrl+shift+d",
        ),
        action("full_screen", to_translate("Full screen, or go back"), Windows, "f11"),
        action(
            "larger",
            to_translate("Make everything larger"),
            Windows,
            "ctrl+plus ctrl+shift+plus ctrl+=",
        ),
        action("smaller", to_translate("Make everything smaller"), Windows, "ctrl+-"),
        action("usual_size", to_translate("The size that suits the screen"), Windows, "ctrl+0"),
        action("ask", to_translate("Ask the agent, or find something"), Agent, "ctrl+k"),
        action("suggest", to_translate("Suggest what to do next"), Agent, SUGGEST_KEYS),
        action("stop_agent", to_translate("Stop the agent"), Agent, "ctrl+shift+x"),
        action("menu", to_translate("Open the SalmOS menu"), Apps, "f10"),
        action("open:drawer", to_translate("Open App drawer"), Apps, "ctrl+shift+a"),
        action("open:files", to_translate("Open Files"), Apps, "ctrl+shift+f"),
        action("open:mail", to_translate("Open Mail"), Apps, "ctrl+shift+m"),
        action("open:chat", to_translate("Open SalmIRC"), Apps, "ctrl+shift+i"),
        action("open:terminal", to_translate("Open Terminal"), Apps, "ctrl+shift+t"),
        action("open:history", to_translate("Open History"), Apps, "ctrl+shift+h"),
        action("open:settings", to_translate("Open Settings"), Apps, "ctrl+,"),
        action("shortcuts", to_translate("Show all shortcuts"), Apps, "f1"),
        action("undo", to_translate("Undo the last change, in any app"), Editing, "ctrl+z"),
        action("redo", to_translate("Redo"), Editing, "ctrl+shift+z ctrl+y"),
    ]
};

/// The keys that a text needs. They can't be changed, and nothing else can have them.
pub const TEXT_KEYS: [(&str, &str); 9] = [
    ("ctrl+a", to_translate("Select everything")),
    ("ctrl+c", to_translate("Copy, or stop a command")),
    ("ctrl+shift+c", to_translate("Copy in the terminal")),
    ("ctrl+x", to_translate("Cut")),
    ("ctrl+v", to_translate("Paste")),
    ("ctrl+l", to_translate("Empty the terminal")),
    ("ctrl+enter", to_translate("Ask the agent, whatever is highlighted")),
    ("ctrl+left ctrl+right ctrl+home ctrl+end", to_translate("Jump over words, or to the ends")),
    ("ctrl+backspace ctrl+delete", to_translate("Delete a word")),
];

/// An action and the keys that it has now.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Shortcut {
    pub action: String,
    pub name: String,
    pub group: Group,
    pub keys: Vec<Keys>,
}

/// All actions with the keys that they have now. The default has the usual keys.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Shortcuts(pub Vec<Shortcut>);

impl Default for Shortcuts {
    fn default() -> Self {
        Shortcuts::in_use(&ChangedKeys::new(), |_| None)
    }
}

impl Shortcuts {
    /// The usual keys with the changes of the person, who wins when both want the same ones.
    /// `app_name` gives the name of an app, or `None` when there is no such app any more.
    pub fn in_use(changed: &ChangedKeys, app_name: impl Fn(&str) -> Option<String>) -> Shortcuts {
        let taken: Vec<Keys> = changed.values().flat_map(|keys| readable(keys)).collect();
        let fixed = ACTIONS.iter().map(|action| {
            let keys = match changed.get(action.id) {
                Some(keys) => readable(keys),
                None => {
                    readable(action.keys).into_iter().filter(|it| !taken.contains(it)).collect()
                }
            };
            let (id, name, group) = (action.id.into(), tr(action.name).into(), action.group);
            Shortcut { action: id, name, group, keys }
        });
        let own = changed.iter().filter(|(id, _)| usual(id).is_none()).filter_map(|(id, keys)| {
            let (name, group) = match (id.strip_prefix(OPEN), id.strip_prefix(ASK)) {
                (Some(app), _) => {
                    (tr_with("Open {app}", &[("app", &(app_name(app)?))]), Group::Apps)
                }
                (_, Some(request)) => (request.to_string(), Group::Agent),
                _ => return None,
            };
            Some(Shortcut { action: id.clone(), name, group, keys: readable(keys) })
        });
        Shortcuts(fixed.chain(own).collect())
    }

    /// What these keys do.
    pub fn find(&self, keys: &Keys) -> Option<&Shortcut> {
        self.0.iter().find(|shortcut| shortcut.keys.contains(keys))
    }

    /// The keys of an action. None for one that has no keys, and for one that doesn't exist.
    pub fn keys_of(&self, action: &str) -> &[Keys] {
        let shortcut = self.0.iter().find(|shortcut| shortcut.action == action);
        shortcut.map_or(&[], |shortcut| &shortcut.keys)
    }

    /// The first keys of an action as people write them, for a hint such as `Press Ctrl+K`. When it
    /// has none, the hint needs other words.
    pub fn hint(&self, action: &str) -> Option<String> {
        self.keys_of(action).first().map(Keys::for_people)
    }

    /// For somebody at another computer: without the requests, which are the person's own words.
    pub fn without_requests(mut self) -> Shortcuts {
        self.0.retain(|shortcut| !shortcut.action.starts_with(ASK));
        self
    }
}

fn usual(action: &str) -> Option<&'static Action> {
    ACTIONS.iter().find(|it| it.id == action)
}

/// Keys from an old file may mean nothing any more. Then they are left out.
fn readable(keys: &str) -> Vec<Keys> {
    keys.split_whitespace().filter_map(|keys| keys.parse().ok()).collect()
}

/// The changes with other keys for one action. `None` gives it the usual ones again. Fails when
/// the keys can't be used, or when something else has them.
pub fn with_keys(
    changed: &ChangedKeys,
    action: &str,
    keys: Option<&str>,
) -> Result<ChangedKeys, OsError> {
    let own = [OPEN, ASK].iter().find_map(|kind| action.strip_prefix(kind));
    if usual(action).is_none() && own.is_none_or(|name| name.trim().is_empty()) {
        return Err(OsError::Invalid(format!("there is no action `{action}`")));
    }
    if action.len() > MAX_REQUEST {
        return Err(OsError::Invalid(tr("this request is too long for a shortcut").into()));
    }
    let mut new = changed.clone();
    new.remove(action);
    let wanted = keys.or(usual(action).map(|action| action.keys)).unwrap_or_default();
    let others = Shortcuts::in_use(&new, |app| Some(app.into()));
    let mut wanted_keys: Vec<Keys> = Vec::new();
    for text in wanted.split_whitespace() {
        let keys: Keys = text.parse()?;
        if let Some(problem) = keys.problem() {
            return Err(OsError::Invalid(problem));
        }
        if let Some(other) = others.find(&keys).filter(|other| other.action != action) {
            let keys = keys.for_people();
            return Err(OsError::Invalid(tr_with(
                "{keys} is taken by \"{action}\"",
                &[("keys", &keys), ("action", &other.name)],
            )));
        }
        if !wanted_keys.contains(&keys) {
            wanted_keys.push(keys);
        }
    }
    let Some(_) = keys else { return Ok(new) };
    let is_usual = usual(action).is_some_and(|it| readable(it.keys) == wanted_keys);
    // An action of the person's own without keys is no shortcut.
    let is_gone = usual(action).is_none() && wanted_keys.is_empty();
    if !is_usual && !is_gone {
        let keys: Vec<String> = wanted_keys.iter().map(Keys::to_string).collect();
        new.insert(action.into(), keys.join(" "));
    }
    Ok(new)
}
