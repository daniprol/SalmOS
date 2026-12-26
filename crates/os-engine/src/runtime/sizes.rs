//! How large everything is on the screen. Only the person changes it. When code of an agent in a window
//! wants to, the person reads in the question what would be how large.

use os_core::display::{PARTS, SizePart, check_scale};
use os_core::{Command, Display, Message, OsError, Settings, Sizes, tr, tr_with};
use serde_json::{Value, json};

use super::Runtime;
use super::settings::with_setting;

/// What an `os.setting` does to how large things are.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum SizeChange {
    Scale(Option<u16>),
    /// Each has a new size, in percent.
    Parts(Vec<(&'static SizePart, u16)>),
    /// It makes no sense.
    Unclear,
}

impl SizeChange {
    /// `None` when a message is not about sizes.
    pub fn read(msg_type: &str, payload: &Value) -> Option<Self> {
        let key = payload["key"].as_str().or_else(|| payload["arg"].as_str());
        let key = key.filter(|_| msg_type == "os.setting")?;
        if key != "scale" && !key.starts_with("sizes") {
            return None;
        }
        let percent = |value: &Value| u16::try_from(value.as_u64()?).ok();
        let value = &payload["value"];
        let change = match (key, value) {
            ("scale", Value::Null) => Some(SizeChange::Scale(None)),
            ("scale", value) => percent(value).map(|scale| SizeChange::Scale(Some(scale))),
            // The parts that are not named have the usual size again.
            ("sizes", Value::Object(sizes)) => {
                let is_known = |key: &String| PARTS.iter().any(|part| part.key == key);
                let size = |part: &'static SizePart| {
                    Some((part, sizes.get(part.key).map_or(Some(100), percent)?))
                };
                let all = PARTS.iter().map(size).collect::<Option<Vec<_>>>();
                all.filter(|_| sizes.keys().all(is_known)).map(SizeChange::Parts)
            }
            (key, value) => {
                let part = PARTS.iter().find(|part| key.strip_prefix("sizes.") == Some(part.key));
                part.zip(percent(value)).map(|one| SizeChange::Parts(vec![one]))
            }
        };
        Some(change.unwrap_or(SizeChange::Unclear))
    }

    /// What it would do, to go after `wants to`, and all about it.
    pub fn in_words(&self, settings: &Settings, display: &Display) -> (String, String) {
        let change = |name: &str, now: String, new: String| {
            tr_with("{name}: {new}. Now: {now}", &[("name", &name), ("new", &new), ("now", &now)])
        };
        let scale_in_words = |scale: Option<u16>| match scale {
            Some(scale) => percent(scale),
            None => automatic(display),
        };
        let detail = match self {
            SizeChange::Scale(new) => {
                vec![change(tr("Scale"), scale_in_words(settings.scale), scale_in_words(*new))]
            }
            SizeChange::Parts(parts) => {
                let old = |part: &SizePart| settings.sizes.of(part.key).unwrap_or(100);
                let is_new = parts.iter().filter(|(part, new)| old(part) != *new);
                is_new
                    .map(|(part, new)| change(tr(part.name), percent(old(part)), percent(*new)))
                    .collect()
            }
            SizeChange::Unclear => Vec::new(),
        };
        (tr("change how large things are").into(), detail.join("\n"))
    }
}

pub(crate) fn percent(number: u16) -> String {
    format!("{number}%")
}

/// The scale of somebody who chose none.
pub(crate) fn automatic(display: &Display) -> String {
    tr_with("Automatic ({scale})", &[("scale", &percent(display.suited))])
}

/// Whether all the sizes in the settings can be used.
pub(super) fn check_sizes(settings: &Settings) -> Result<(), OsError> {
    check_scale(settings.scale)?;
    settings.sizes.check()
}

impl Runtime {
    /// Tells the OS which screen it is on, and how large everything is there now. The one who draws the
    /// desktop works that out from [`Runtime::scale`].
    pub fn set_display(&mut self, display: Display) {
        if self.display != display {
            let is_new_scale = self.display.scale != display.scale;
            self.display = display;
            self.version += 1;
            if is_new_scale {
                self.look_at_pages_again();
            }
        }
    }

    /// The scale that the person wants, in percent. `None` for what suits the screen.
    pub fn scale(&self) -> Option<u16> {
        self.settings.scale
    }

    /// The sizes that the person wants.
    pub fn sizes(&self) -> Sizes {
        self.settings.sizes
    }

    /// For the program that starts the OS, such as with `--scale`.
    pub fn set_scale(&mut self, scale: Option<u16>) -> Result<(), OsError> {
        check_scale(scale)?;
        self.settings.scale = scale;
        self.version += 1;
        self.save_settings()
    }

    /// `os.scale`: the next larger or smaller scale, or the one that suits the screen. At the end of the
    /// list nothing happens.
    pub(crate) fn step_scale(&mut self, message: &Message) -> Result<(), OsError> {
        let step = message.payload["step"].as_i64();
        let step = step.or_else(|| message.text("arg")?.parse().ok());
        let step = step.ok_or_else(|| {
            OsError::Invalid(
                "the message needs `step`: 1 for larger, -1, or 0 for automatic".into(),
            )
        })?;
        match step {
            0 => self.set_scale(None),
            _ => match self.display.next_scale(step) {
                Some(scale) => self.set_scale(Some(scale)),
                None => Ok(()),
            },
        }
    }

    /// Whether a command about sizes can work, so that the person is not asked in vain.
    pub(crate) fn check_size_change(&self, command: &Command) -> Result<(), OsError> {
        let Command::Send { msg_type, payload, .. } = command else { return Ok(()) };
        if SizeChange::read(msg_type, payload).is_none() {
            return Ok(());
        }
        let key = payload["key"].as_str().or_else(|| payload["arg"].as_str()).unwrap_or_default();
        let new = with_setting(&self.settings, key, &payload["value"])?;
        if json!(new) == json!(self.settings) {
            return Err(OsError::Invalid(format!("`{key}` has this value already")));
        }
        Ok(())
    }
}
