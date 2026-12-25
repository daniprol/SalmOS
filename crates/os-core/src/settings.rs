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
    pub agent: AgentSettings,
}

/// Which language model is the agent.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct AgentSettings {
    /// The `id` of a [`Provider`]. Without one there is no agent.
    pub provider: String,
    /// Where the provider is, when the person has to say it.
    pub address: String,
    /// The model that works on requests. Empty for the usual one of the provider.
    pub large_model: String,
    /// The model that offers suggestions. Empty for the usual one.
    pub small_model: String,
}

/// Somebody whose language models can be the agent, as the settings show them.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Provider {
    /// Also the name of its key.
    pub id: String,
    /// For people.
    pub name: String,
    /// The models to choose from. Without any, the person writes their names.
    pub models: Vec<String>,
    pub large_model: String,
    pub small_model: String,
    /// The web page where people get a key. Empty when it works without one.
    pub key_page: String,
    /// The environment variable that has a key now. Empty when there is none.
    pub key_variable: String,
    /// What to write as the address, when the person has to say it. Empty when it is known.
    pub address: String,
}

/// How the person can choose the agent, for the settings.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct AgentSetup {
    pub providers: Vec<Provider>,
    /// Where a key goes, in words.
    pub keys_go_to: String,
    pub connection: Connection,
}

/// What came of the last try to reach the agent.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Connection {
    /// Nobody tried yet.
    #[default]
    Untried,
    Trying,
    Works,
    /// Why not.
    Failed(String),
}

impl Default for Settings {
    fn default() -> Self {
        Settings { suggestions: true, agent: AgentSettings::default() }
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
    /// Where they go, in words, to stand after `The key is kept in`.
    pub place: String,
    pub keep: KeepSecret,
}

/// Keeps a key under a name: `keep(name, key)`. An empty key means to forget it. It may take as long
/// as it needs, because the person may have to unlock something first.
pub type KeepSecret = Arc<dyn Fn(&str, &str) -> Result<(), OsError> + Send + Sync>;
