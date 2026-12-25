//! What a person can set, and where keys go.

use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::error::OsError;

/// Every setting that lasts, with its default. The theme is not here, because `os.theme` is a
/// message of its own.
///
/// `os.setting { key, value }` changes one, and only the person at this computer can send it. The
/// key of a field in a group is written with a dot, such as `budget.daily_usd`. Agents can read
/// the settings, so nothing secret belongs here.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Whether the agent may look at what the person does, and offer something.
    pub suggestions: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings { suggestions: true }
    }
}

/// Where keys for other services are kept, outside of everything that an app or an agent can see.
///
/// A key goes from the keyboard straight to `keep`: an `Input` with `secret` and the id
/// `os.secret:<name>` sends it when Enter is pressed, and it is taken out of the message before the
/// event is stored. Nothing in the engine can read it back.
pub struct Secrets {
    /// The names of the keys that are there.
    pub names: Vec<String>,
    pub keep: KeepSecret,
}

/// Keeps a key under a name: `keep(name, key)`. An empty key means to forget it. It may take as long
/// as it needs, because the person may have to unlock something first.
pub type KeepSecret = Arc<dyn Fn(&str, &str) -> Result<(), OsError> + Send + Sync>;
