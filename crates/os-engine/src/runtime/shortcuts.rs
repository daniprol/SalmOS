//! Changes the keyboard shortcuts. Only the person does that, because a shortcut acts with their
//! rights. An agent can propose keys for an action or an app, and then the person is asked. It can't
//! propose a request to itself: later nobody could tell its words from the person's own.

use os_core::shortcut::{ASK, ChangedKeys, with_keys};
use os_core::{Command, Keys, OsError, Shortcuts, tr, tr_with};
use serde_json::{Value, json};

use super::Runtime;

/// The name of the shortcuts among the settings.
const SHORTCUTS: &str = "shortcuts";

/// What a change of the settings does to the shortcuts.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum KeyChange<'a> {
    /// Everything is as usual again.
    Reset,
    /// Other keys for this action, or the usual ones.
    Keys { action: &'a str, keys: Option<&'a str> },
    /// It makes no sense.
    Unclear,
}

impl<'a> KeyChange<'a> {
    /// `None` when a message is not about shortcuts.
    pub fn read(msg_type: &str, payload: &'a Value) -> Option<Self> {
        let key = payload["key"].as_str().or_else(|| payload["arg"].as_str());
        let rest = key.filter(|_| msg_type == "os.setting")?.strip_prefix(SHORTCUTS)?;
        let value = &payload["value"];
        let action = rest.strip_prefix('.');
        Some(match (action, value) {
            (None, Value::Object(map)) if rest.is_empty() && map.is_empty() => KeyChange::Reset,
            (Some(action), Value::Null) => KeyChange::Keys { action, keys: None },
            (Some(action), Value::String(keys)) => KeyChange::Keys { action, keys: Some(keys) },
            _ => KeyChange::Unclear,
        })
    }

    /// Whether somebody else than the person can ask for it.
    pub fn can_be_proposed(self) -> bool {
        matches!(self, KeyChange::Keys { action, .. } if !action.starts_with(ASK))
    }

    fn apply(self, changed: &ChangedKeys) -> Result<ChangedKeys, OsError> {
        match self {
            KeyChange::Reset => Ok(ChangedKeys::new()),
            KeyChange::Keys { action, keys } => with_keys(changed, action, keys),
            KeyChange::Unclear => Err(OsError::Invalid(
                "a shortcut needs `key` such as `shortcuts.open:notes`, and `value` such as `alt+n`"
                    .into(),
            )),
        }
    }

    /// What it would do, to go after `wants to`, and all about it.
    pub fn in_words(self, shortcuts: &Shortcuts) -> (String, String) {
        let KeyChange::Keys { action, keys } = self else {
            return (tr("change the keyboard shortcuts").into(), String::new());
        };
        let known = shortcuts.0.iter().find(|shortcut| shortcut.action == action);
        let name = known.map_or(action, |shortcut| &shortcut.name);
        let words = |keys: Vec<Keys>| match keys.iter().map(Keys::for_people).collect::<Vec<_>>() {
            none if none.is_empty() => tr("no keys").to_string(),
            all => all.join(", "),
        };
        let new = match keys {
            Some(keys) => {
                words(keys.split_whitespace().filter_map(|keys| keys.parse().ok()).collect())
            }
            None => tr("the usual keys").into(),
        };
        let now = words(shortcuts.keys_of(action).to_vec());
        (
            tr("change a keyboard shortcut").into(),
            format!("{name}: {new}\n{}", tr_with("Now: {keys}", &[("keys", &now)])),
        )
    }
}

impl Runtime {
    /// The shortcuts that are in use.
    pub(crate) fn shortcuts(&self) -> Shortcuts {
        Shortcuts::in_use(&self.settings.shortcuts, |app| self.app_name(app))
    }

    fn app_name(&self, id: &str) -> Option<String> {
        let saved = self.saved_apps().into_iter().map(|app| app.info);
        let mut apps = self.registry.infos().into_iter().chain(saved);
        apps.find(|app| app.id == id).map(|app| app.title)
    }

    /// `os.setting` for shortcuts, once it is clear that the person wants it.
    pub(super) fn change_shortcuts(&mut self, change: KeyChange) -> Result<(), OsError> {
        self.settings.shortcuts = change.apply(&self.settings.shortcuts)?;
        Ok(())
    }

    /// Whether a command about shortcuts can work, so that the person is not asked in vain.
    pub(crate) fn check_shortcuts(&self, command: &Command) -> Result<(), OsError> {
        let Command::Send { msg_type, payload, .. } = command else { return Ok(()) };
        let Some(change) = KeyChange::read(msg_type, payload) else { return Ok(()) };
        if let KeyChange::Keys { action, .. } = change
            && let Some(app) = action.strip_prefix(os_core::shortcut::OPEN)
            && self.app_name(app).is_none()
        {
            return Err(OsError::UnknownApp(app.into()));
        }
        change.apply(&self.settings.shortcuts).map(|_| ())
    }

    /// The shortcuts for an agent, which are too many to describe one by one: only their keys.
    pub(crate) fn describe_shortcuts(&self) -> Value {
        let all = self.shortcuts().without_requests().0.into_iter();
        let one = |it: os_core::Shortcut| {
            let keys: Vec<String> = it.keys.iter().map(Keys::to_string).collect();
            (it.action, json!(keys.join(" ")))
        };
        Value::Object(all.map(one).collect())
    }
}
