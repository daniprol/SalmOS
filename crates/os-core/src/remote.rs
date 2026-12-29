//! The viewer's side of a shared desktop: a copy of somebody else's desktop that follows the original.
//!
//! The host sends its desktop once and then what changed. How the packets travel is up to the
//! [`Transport`]. What the host shares, and who may do what there, is in [`crate::share`].
//!
//! - `reading`: what happens when the host is newer and has something that this SalmOS doesn't know.

mod reading;

use std::collections::BTreeMap;
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use self::reading::Reading;
use crate::error::OsError;
use crate::event::Message;
use crate::language::tr_with;
use crate::package::Package;
use crate::ports::{NetPacket, PatchOp, Transport};
use crate::share::{Baggage, Role};
use crate::ui::Desktop;
use crate::version::Version;

/// The name of each person, and the id of the window they are looking at.
pub type People = BTreeMap<String, Option<String>>;

const MAX_NAME: usize = 32;

/// The name of a person or a device as others see it. It keeps letters, digits and a few signs, so that a name
/// can't pretend to be something else. `None` when nothing is left.
pub fn clean_name(wanted: &str) -> Option<String> {
    let kept = wanted.chars().filter(|c| c.is_alphanumeric() || " -_.".contains(*c));
    let kept: String = kept.take(MAX_NAME).collect();
    Some(kept.trim().to_string()).filter(|name| !name.is_empty())
}

/// Goes to the desktop of a link, with the name that others see there. It calls the function when something
/// arrived. Waits for the connection, so it belongs on a background thread.
pub type JoinDesktop =
    Arc<dyn Fn(&str, &str, Heard) -> Result<Box<dyn Transport>, OsError> + Send + Sync>;
pub type Heard = Box<dyn Fn() + Send + Sync>;

/// The first words of a host to somebody who may come in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Welcome {
    /// Whose computer it is, such as `Dani`.
    pub host: String,
    /// The name of the window or workspace that is shared. Empty for the whole desktop.
    pub title: String,
    /// What the guest may do.
    pub role: Role,
    /// Whether it is a workspace, which can have many windows.
    #[serde(default)]
    pub is_space: bool,
    /// The [`Version`] of the host. Empty from 0.6.0 and older ones.
    #[serde(default)]
    pub salmos: String,
}

/// A copy of somebody else's desktop that stays up to date.
pub struct RemoteDesktop {
    transport: Box<dyn Transport>,
    /// The version of `state`. `None` while waiting for a snapshot.
    version: Option<u64>,
    /// The JSON as the host has it, also what this SalmOS can't read, so that the next change fits.
    state: Value,
    reading: Reading,
    people: People,
    welcome: Option<Welcome>,
    /// What arrived after [`RemoteDesktop::fetch`].
    package: Option<Package>,
}

impl RemoteDesktop {
    /// Asks the host for its desktop. The first `poll` that returns `true` has it.
    pub fn new(mut transport: Box<dyn Transport>) -> Result<Self, OsError> {
        transport.send(&NetPacket::Subscribe)?;
        Ok(RemoteDesktop {
            transport,
            version: None,
            state: Value::Null,
            reading: Reading::default(),
            people: People::new(),
            welcome: None,
            package: None,
        })
    }

    pub fn desktop(&self) -> &Desktop {
        &self.reading.desktop
    }

    /// Whether the host has something that this SalmOS can't show, in this window or anywhere.
    pub fn is_partial(&self, window: Option<&str>) -> bool {
        let Some(window) = window else { return self.reading.is_partial };
        self.reading.partial_windows.iter().any(|id| id == window)
    }

    /// Says why something is missing. `name` is the one of the host.
    pub fn why_partial(&self, name: &str) -> String {
        let theirs = self.welcome.as_ref().and_then(|it| it.salmos.parse::<Version>().ok());
        match (theirs, Version::own()) {
            (Some(theirs), own) if theirs > own => tr_with(
                "{name} has SalmOS {theirs}, and you have {own}. Update to see everything",
                &[("name", &name), ("theirs", &theirs), ("own", &own)],
            ),
            _ => tr_with(
                "{name} has another version of SalmOS. Update both to see everything",
                &[("name", &name)],
            ),
        }
    }

    /// Whose desktop it is. `None` until the host has said it.
    pub fn welcome(&self) -> Option<&Welcome> {
        self.welcome.as_ref()
    }

    /// Asks for something to take along. It is in [`RemoteDesktop::take_package`] later.
    pub fn fetch(&mut self, what: Baggage) -> Result<(), OsError> {
        self.transport.send(&NetPacket::Fetch { what })
    }

    pub fn take_package(&mut self) -> Option<Package> {
        self.package.take()
    }

    /// The other remote people who are looking at a window.
    pub fn people(&self) -> &People {
        &self.people
    }

    /// Handles what arrived. Returns true when the desktop or the people changed or a package came,
    /// and an error when the connection closed.
    pub fn poll(&mut self) -> Result<bool, OsError> {
        let mut desktop_changed = false;
        let mut more_changed = false;
        let connection = loop {
            match self.transport.try_recv() {
                Ok(Some(NetPacket::Snapshot { version, desktop })) => {
                    self.state = desktop;
                    self.version = Some(version);
                    // The host sends everybody's place again after a snapshot.
                    self.people.clear();
                    desktop_changed = true;
                }
                Ok(Some(NetPacket::Patch { version, ops })) => {
                    // While waiting for a snapshot, patches are of no use.
                    let Some(current) = self.version else { continue };
                    if version <= current {
                        continue;
                    }
                    if version == current + 1 && apply(&mut self.state, &ops).is_ok() {
                        self.version = Some(version);
                        desktop_changed = true;
                    } else {
                        self.version = None;
                        self.transport.send(&NetPacket::Subscribe)?;
                    }
                }
                Ok(Some(NetPacket::Presence { name, window_id })) => {
                    match window_id {
                        Some(_) => self.people.insert(name, window_id),
                        None => self.people.remove(&name),
                    };
                    more_changed = true;
                }
                Ok(Some(NetPacket::Package { package })) => {
                    self.package = Some(*package);
                    more_changed = true;
                }
                Ok(Some(NetPacket::Welcome(welcome))) => self.welcome = Some(welcome),
                Ok(Some(_)) => {}
                Ok(None) => break Ok(()),
                Err(error) => break Err(error),
            }
        };
        // `state` may be half patched while waiting for a snapshot. Then the old desktop stays.
        if desktop_changed && self.version.is_some() {
            self.reading = reading::read(&self.state)?;
        }
        connection.map(|()| desktop_changed || more_changed)
    }

    /// Asks the host to do something. The host puts our name on it, and ignores it when we are
    /// not allowed to do that.
    pub fn send(&mut self, message: Message) -> Result<(), OsError> {
        self.transport.send(&NetPacket::Dispatch { message })
    }

    /// Tells the others which window we are looking at. The host fills in our name.
    pub fn look_at(&mut self, window_id: Option<String>) -> Result<(), OsError> {
        self.transport.send(&NetPacket::Presence { name: String::new(), window_id })
    }
}

/// Applies changes in order. When it fails, `value` may be half changed: ask for a new copy.
pub fn apply(value: &mut Value, ops: &[PatchOp]) -> Result<(), OsError> {
    for op in ops {
        let (PatchOp::Set { path, .. } | PatchOp::Remove { path }) = op;
        apply_one(value, op)
            .ok_or_else(|| OsError::Invalid(format!("the change doesn't fit at `{path}`")))?;
    }
    Ok(())
}

/// `None` when the path leads nowhere.
fn apply_one(root: &mut Value, op: &PatchOp) -> Option<()> {
    match op {
        PatchOp::Set { path, value } if path.is_empty() => *root = value.clone(),
        PatchOp::Set { path, value } => match parent_and_key(root, path)? {
            (Value::Object(map), key) => {
                map.insert(key, value.clone());
            }
            (Value::Array(items), key) => {
                let index: usize = key.parse().ok()?;
                if index == items.len() {
                    items.push(value.clone());
                } else {
                    *items.get_mut(index)? = value.clone();
                }
            }
            _ => return None,
        },
        PatchOp::Remove { path } => match parent_and_key(root, path)? {
            (Value::Object(map), key) => {
                map.remove(&key)?;
            }
            (Value::Array(items), key) => {
                let index = key.parse().ok().filter(|index| *index < items.len())?;
                items.remove(index);
            }
            _ => return None,
        },
    }
    Some(())
}

fn parent_and_key<'a>(root: &'a mut Value, path: &str) -> Option<(&'a mut Value, String)> {
    let (parent, key) = path.rsplit_once('/')?;
    Some((root.pointer_mut(parent)?, key.replace("~1", "/").replace("~0", "~")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_short_and_harmless() {
        assert_eq!(clean_name("José 2").as_deref(), Some("José 2"));
        assert_eq!(clean_name(" \u{202e}ana:\n\u{1b}[31m ").as_deref(), Some("ana31m"));
        assert_eq!(clean_name("\u{200b}\t"), None);
        assert_eq!(clean_name(&"x".repeat(1_000)).unwrap().len(), MAX_NAME);
    }
}
