//! Keys that are pressed together, such as `ctrl+shift+d`: reading, writing, and which can be used.

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

use super::TEXT_KEYS;
use crate::error::OsError;
use crate::language::{to_translate, tr, tr_with};

const IS_MAC: bool = cfg!(target_os = "macos");

/// The keys with a name, and how people write it. All others are named by the character that they type.
const NAMED: [(&str, &str); 17] = [
    ("enter", to_translate("key|Enter")),
    ("escape", to_translate("key|Esc")),
    ("tab", to_translate("key|Tab")),
    ("backspace", to_translate("key|Backspace")),
    ("delete", to_translate("key|Delete")),
    ("left", to_translate("key|Left")),
    ("right", to_translate("key|Right")),
    ("up", to_translate("key|Up")),
    ("down", to_translate("key|Down")),
    ("home", to_translate("key|Home")),
    ("end", to_translate("key|End")),
    ("pageup", to_translate("key|Page Up")),
    ("pagedown", to_translate("key|Page Down")),
    ("space", to_translate("key|Space")),
    // Because a plus stands between the keys.
    ("plus", "+"),
    ("insert", to_translate("key|Insert")),
    ("menu", to_translate("key|Menu")),
];

/// One key with the keys that are held meanwhile. `ctrl` is Cmd on a Mac.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Keys {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    /// The Windows key. Most window managers keep it for themselves.
    pub meta: bool,
    /// Such as `d`, `f5` or `left`, in small letters.
    pub key: String,
}

impl Keys {
    /// As people write them, one text for each key: `Ctrl`, `Shift`, `D`.
    pub fn caps(&self) -> Vec<String> {
        let (ctrl, alt) = if IS_MAC { ("Cmd", "Option") } else { (tr("key|Ctrl"), "Alt") };
        let held = [
            (self.ctrl, ctrl),
            (self.alt, alt),
            (self.shift, tr("key|Shift")),
            (self.meta, "Super"),
        ];
        let held = held.into_iter().filter(|(is_held, _)| *is_held).map(|(_, name)| name.into());
        let named = NAMED.iter().find(|(name, _)| *name == self.key);
        let key = named.map_or_else(|| self.key.to_uppercase(), |(_, words)| tr(words).to_string());
        held.chain([key]).collect()
    }

    /// Such as `Ctrl+Shift+D`.
    pub fn for_people(&self) -> String {
        self.caps().join("+")
    }

    /// Whether the key types a character when nothing is held.
    pub fn types_character(&self) -> bool {
        let mut letters = self.key.chars();
        letters.next().is_some() && letters.next().is_none()
            || ["space", "plus"].contains(&self.key.as_str())
    }

    fn is_function_key(&self) -> bool {
        let number = self.key.strip_prefix('f').and_then(|number| number.parse::<u8>().ok());
        number.is_some_and(|number| (1..=24).contains(&number))
    }

    /// Why no action can have these keys. `None` when one can.
    pub fn problem(&self) -> Option<String> {
        let keys = self.for_people();
        if !(self.ctrl || self.alt || self.meta || self.is_function_key()) {
            return Some(tr_with(
                "{keys} is for typing. Hold Ctrl or Alt too, or use an F key",
                &[("keys", &keys)],
            ));
        }
        // Whoever selects a text holds Shift too.
        let unshifted = Keys { shift: false, ..self.clone() };
        let is_text_key = |(all, what): &(&'static str, &'static str)| {
            let mut all = all.split(' ').filter_map(|keys| keys.parse::<Keys>().ok());
            let is_same =
                all.any(|keys| keys == *self || keys == unshifted && !self.types_character());
            is_same.then_some(*what)
        };
        if let Some(what) = TEXT_KEYS.iter().find_map(is_text_key) {
            return Some(tr_with(
                "{keys} is always for this: {what}",
                &[("keys", &keys), ("what", &tr(what))],
            ));
        }
        // Many keyboards have a key that is Ctrl and Alt together, to type characters such as @.
        if self.types_character() && self.alt && (self.ctrl || IS_MAC) {
            return Some(tr_with("{keys} types a character on some keyboards", &[("keys", &keys)]));
        }
        None
    }
}

impl fmt::Display for Keys {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let held =
            [(self.ctrl, "ctrl"), (self.alt, "alt"), (self.shift, "shift"), (self.meta, "super")];
        for (_, name) in held.iter().filter(|(is_held, _)| *is_held) {
            write!(f, "{name}+")?;
        }
        f.write_str(&self.key)
    }
}

impl FromStr for Keys {
    type Err = OsError;

    fn from_str(text: &str) -> Result<Self, OsError> {
        let unknown = || {
            OsError::Invalid(tr_with(
                "`{text}` is not a key, such as ctrl+shift+d",
                &[("text", &text)],
            ))
        };
        let mut parts: Vec<String> = text.split('+').map(str::to_lowercase).collect();
        let mut keys = Keys { key: parts.pop().unwrap_or_default(), ..Keys::default() };
        for part in parts {
            match part.as_str() {
                "ctrl" | "cmd" => keys.ctrl = true,
                "alt" | "option" => keys.alt = true,
                "shift" => keys.shift = true,
                "super" | "win" => keys.meta = true,
                _ => return Err(unknown()),
            }
        }
        let is_named = NAMED.iter().any(|(name, _)| *name == keys.key);
        let is_visible = !keys.key.chars().any(|ch| ch.is_whitespace() || ch.is_control());
        let is_known = is_named || keys.is_function_key() || keys.types_character() && is_visible;
        if is_known { Ok(keys) } else { Err(unknown()) }
    }
}

impl TryFrom<String> for Keys {
    type Error = OsError;

    fn try_from(text: String) -> Result<Self, OsError> {
        text.parse()
    }
}

impl From<Keys> for String {
    fn from(keys: Keys) -> Self {
        keys.to_string()
    }
}
