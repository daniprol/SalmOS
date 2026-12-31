//! What a person can set, and where keys go.

use std::collections::BTreeMap;
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::display::Sizes;
use crate::error::OsError;
use crate::language::Language;
use crate::shortcut::ChangedKeys;
use crate::usage::{Period, UsageReport};

/// Every setting that lasts, with its default. The theme is not here, because `os.theme` is a
/// message of its own.
///
/// `os.setting { key, value }` changes one, and only the person at this computer can send it. The
/// key of a field in a group is written with a dot, such as `budget.daily_usd`. Agents can read
/// the settings, so nothing secret belongs here.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// The language of SalmOS. `None` for the one of the computer.
    pub language: Option<Language>,
    /// How large the whole desktop is, in percent. `None` for what suits the screen.
    pub scale: Option<u16>,
    /// The sizes of texts, icons and more, in percent.
    pub sizes: Sizes,
    /// Whether the agent may see what the person copies, in any program. Passwords are copied too, so
    /// this is off until the person wants it.
    pub clipboard: bool,
    /// Whether the small model may read each new letter and suggest the next step without being asked. Letters are private and
    /// each one costs something, so this is off until the person wants it.
    pub mail_hints: bool,
    /// What the person wrote about themselves for their agent, which gets it with each request, see
    /// [`crate::AgentRequest::about_person`]. Nobody can propose a change here, not even with a question.
    pub about_you: String,
    pub agent: AgentSettings,
    /// Whether agents outside of SalmOS may ask for windows, see [`crate::Door`]. Off until the person wants it, and nobody
    /// can propose a change here either.
    pub outside: bool,
    pub budget: Budget,
    /// The keyboard shortcuts that are not the usual ones, by action. See [`crate::shortcut`].
    pub shortcuts: ChangedKeys,
    /// The tools of outside services that the person switched on or off, by id. The others are on when
    /// they only read, or when the person added their server. Nobody can propose a change here, not even with a question.
    pub tools: BTreeMap<String, bool>,
    /// The tools of added servers that only read, as the person says, by id. The value is [`crate::Said::version`],
    /// so this counts only for the tool as it was then. For all others SalmOS asks each time. Nobody can propose a
    /// change here either.
    pub tools_that_read: BTreeMap<String, String>,
    /// The skills that the person switched on or off, by name. The others are on. Only `os.switch_skill` changes it.
    pub skills: BTreeMap<String, bool>,
    /// What is on the desktop. Only `os.pin`, `os.unpin` and `os.reset_icons` change it.
    pub icons: Icons,
    /// The addresses of web pages that the person keeps, in the order in which they came. Without the
    /// titles, because websites write those and agents read this.
    pub bookmarks: Vec<String>,
    pub online: OnlineSettings,
}

impl Settings {
    /// How many letters `about_you` can have. It is a page, and each request pays for it.
    pub const MAX_ABOUT_YOU: usize = 4000;

    /// Whether a text is too long for `about_you`.
    pub fn is_too_much_about_you(text: &str) -> bool {
        text.chars().count() > Settings::MAX_ABOUT_YOU
    }
}

/// How the person meets others who use SalmOS, see [`crate::online`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct OnlineSettings {
    /// The address of the server, at first [`OnlineSettings::SERVER`]. Without one, SalmOS talks to none.
    pub server: String,
    /// The person's own handle, without the `@`. Empty until they choose one.
    pub handle: String,
    /// How others see the person, such as `Dani`. Empty for their name on this computer.
    pub name: String,
}

impl OnlineSettings {
    /// The public server of SalmOS. `.github/workflows/server.yml` puts it online.
    pub const SERVER: &str = "https://salmos.daniprol.workers.dev";
}

impl Default for OnlineSettings {
    fn default() -> Self {
        OnlineSettings {
            server: OnlineSettings::SERVER.into(),
            handle: String::new(),
            name: String::new(),
        }
    }
}

/// The icons on the desktop, by the ids of their widgets: `os.open:files` for an app, and
/// `os.open_path:notes/plan.md` for a file or folder of the workspace.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Icons {
    /// Those that the person pinned or moved, in their order. The other apps of SalmOS come after them.
    pub order: Vec<String>,
    /// The apps of SalmOS that the person took away.
    pub hidden: Vec<String>,
}

/// Which language model is the agent.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct AgentSettings {
    /// The `id` of a [`Provider`]. Without one there is no agent.
    pub provider: String,
    /// Where the provider is, when the person has to say it or wants another place.
    pub address: String,
    /// The model that works on requests. Empty for the usual one of the provider.
    pub large_model: String,
    /// How much that model thinks. Empty for the usual effort.
    pub large_effort: String,
    /// The model that reads new letters, and does what nobody waits for when the budget gets low. Empty for
    /// the usual one.
    pub small_model: String,
    /// Like `large_effort`.
    pub small_effort: String,
}

/// How much the agent may use. A limit of zero is no limit. The money is an estimate, so a limit
/// is no promise about the bill.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Budget {
    pub daily_usd: f64,
    pub monthly_usd: f64,
    /// For one request, from the question to the last answer.
    pub request_tokens: u64,
    /// Whether work that nobody waits for gets the small model when a limit is near.
    pub save: bool,
    /// The day on which the person said to go on although a limit is reached, like
    /// [`crate::UsageReport::day`].
    pub go_on: String,
}

impl Default for Budget {
    fn default() -> Self {
        Budget {
            daily_usd: 5.0,
            monthly_usd: 50.0,
            request_tokens: 1_000_000,
            save: true,
            go_on: String::new(),
        }
    }
}

impl Budget {
    /// How much of the daily and of the monthly limit is used. 1 is all of it.
    pub fn used(&self, report: &UsageReport) -> [f64; 2] {
        let share = |period: &Period, limit: f64| {
            if limit > 0.0 { period.total.cost_usd / limit } else { 0.0 }
        };
        [share(&report.today, self.daily_usd), share(&report.month, self.monthly_usd)]
    }

    /// Whether only the person can decide to go on, and has not done so today.
    pub fn is_used_up(&self, report: &UsageReport) -> bool {
        self.go_on != report.day && self.used(report).iter().any(|used| *used >= 1.0)
    }

    /// Whether at least 80 % of a limit are used.
    pub fn is_low(&self, report: &UsageReport) -> bool {
        self.used(report).iter().any(|used| *used >= 0.8)
    }
}

/// Somebody whose language models can be the agent, as the settings show them.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Provider {
    /// Also the name of its key, see [`Provider::key_name`].
    pub id: String,
    /// For people.
    pub name: String,
    /// The models to choose from. Without any, the person writes their names.
    pub models: Vec<String>,
    pub large_model: String,
    pub small_model: String,
    /// How much its models can think, the least first.
    pub efforts: Vec<String>,
    /// The web page where people get a key. Empty when it works without one.
    pub key_page: String,
    /// The environment variable that has a key now. Empty when there is none.
    pub key_variable: String,
    /// The usual address, when the person can write another one. Empty when they can't.
    pub address: String,
}

impl Provider {
    /// The name of the key for the server at `address`, which is empty for the usual one. Each server has a
    /// key of its own, so that none ever gets the key of another after the address was changed.
    pub fn key_name(&self, address: &str) -> String {
        let server = server_of(address);
        if self.address.is_empty() || server.is_empty() || server == server_of(&self.address) {
            return self.id.clone();
        }
        format!("{}@{server}", self.id)
    }
}

/// The part of an address that says who gets what is sent there, such as `https://example.com:8080`.
fn server_of(address: &str) -> String {
    let address = address.trim();
    let start = address.find("://").map_or(0, |place| place + "://".len());
    let end = address[start..].find(['/', '?', '#']).map_or(address.len(), |place| start + place);
    address[..end].to_lowercase()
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

/// Where keys for other services are kept, outside of everything that an app or an agent can see.
///
/// A key goes from the keyboard straight to `keep`: an `Input` with `secret` and the id
/// `os.secret:<name>` sends it when Enter is pressed, and it is taken out of the message before the
/// event is stored. Nothing in the engine can read it back.
pub struct Secrets {
    /// The names of the keys that are there.
    pub names: Vec<String>,
    /// Where they go, in words, to stand after `The key is kept in`.
    pub place: Box<dyn Fn() -> String>,
    pub keep: KeepSecret,
}

/// Keeps a key under a name: `keep(name, key)`. An empty key means to forget it. It may take as long
/// as it needs, because the person may have to unlock something first.
pub type KeepSecret = Arc<dyn Fn(&str, &str) -> Result<(), OsError> + Send + Sync>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_server_has_a_key_of_its_own() {
        let mut cloud = Provider {
            id: "cloud".into(),
            address: "https://cloud.example/v1".into(),
            ..Provider::default()
        };
        for same in [
            "",
            " ",
            "https://cloud.example/v1/",
            "https://Cloud.example",
            "https://cloud.example?x",
        ] {
            assert_eq!(cloud.key_name(same), "cloud", "{same}");
        }
        for (other, name) in [
            ("https://Other.example/openai/v1 ", "cloud@https://other.example"),
            ("https://other.example/v2", "cloud@https://other.example"),
            ("http://cloud.example/v1", "cloud@http://cloud.example"),
            ("https://cloud.example:8080/v1", "cloud@https://cloud.example:8080"),
            ("https://cloud.example.evil.example/v1", "cloud@https://cloud.example.evil.example"),
            ("https://cloud.example@evil.example/v1", "cloud@https://cloud.example@evil.example"),
            ("cloud.example/v1", "cloud@cloud.example"),
        ] {
            assert_eq!(cloud.key_name(other), name);
        }
        cloud.address.clear();
        assert_eq!(cloud.key_name("https://other.example"), "cloud", "it has only one address");
    }
}
