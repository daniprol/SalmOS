//! Servers that the person adds: any that speaks MCP, at an address or as a program on this computer.
//!
//! To the rest of SalmOS each one is a [`Service`]. SalmOS knows none of them, so what a server says about its
//! tools is only a claim, and foreign text. The way to them is an adapter, `os-adapters/src/servers`.

use std::sync::Arc;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::error::OsError;
use crate::service::Service;

/// What is particular about a service that the person added.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Added {
    /// Its address, or the whole command that starts it. Every secret in it is only dots.
    pub place: String,
    /// It is a program on this computer, which can do everything that the person can.
    pub is_program: bool,
    /// A program starts only after the person said yes to it.
    pub may_start: bool,
    /// Every value that only the person knows, such as a key.
    pub values: Vec<ServerValue>,
    /// It lets nobody in before the person signs in with their web browser.
    pub wants_sign_in: bool,
    /// The person has signed in there.
    pub is_signed_in: bool,
    /// It was reached at least once, so its tools are known.
    pub was_reached: bool,
}

impl Added {
    /// Whether its tools can be used now.
    pub fn is_ready(&self) -> bool {
        let is_open = self.may_start || !self.is_program;
        is_open && self.was_reached && !self.lacks_value() && !self.wants_sign_in
    }

    /// Whether the person still has to enter something.
    pub fn lacks_value(&self) -> bool {
        self.values.iter().any(|value| !value.is_there)
    }
}

/// A value that a server needs before it can work.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ServerValue {
    /// Its name in [`crate::Secrets`].
    pub key: String,
    /// What the server calls it, such as `API_KEY`.
    pub label: String,
    /// The person has entered it.
    pub is_there: bool,
}

/// What an added server says about one of its tools. Nobody checked any of it.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Said {
    /// It claims that the tool changes nothing.
    pub only_reads: bool,
    /// It says that the tool changes something. When it says neither, nobody knows, and the person decides.
    #[serde(default)]
    pub changes: bool,
    /// The JSON schema of the arguments.
    pub schema: Value,
    /// Stands for all that the server says about the tool, and for the server itself. What the person decided
    /// about the tool counts only while this is the same.
    pub version: String,
}

/// A server from the public list of the Model Context Protocol, which anybody can publish in.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct FoundServer {
    pub name: String,
    pub about: String,
    /// Who published it, such as `notion.com` or `github.com/ana`. The list checks that they own this name.
    pub publisher: String,
    /// The same as in [`Added`].
    pub place: String,
    pub is_program: bool,
    /// For [`Servers::add`].
    pub config: String,
}

/// What came of the last things that the person did to add a server, for the page about connections.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Adding {
    /// Grows with each result of adding.
    pub number: u64,
    /// The ids of the servers that are new, or why there are none.
    pub added: Vec<String>,
    pub problem: String,
    /// The words that the public list was searched for.
    pub words: String,
    /// `None` until the list has answered.
    pub found: Option<Vec<FoundServer>>,
    pub find_problem: String,
}

/// Does something with a text from the person, or with the id of a server.
type Way<T> = Arc<dyn Fn(&str) -> Result<T, OsError> + Send + Sync>;

/// The way to the servers that the person adds. Only `list` is quick. No error has a secret in it.
#[derive(Clone)]
pub struct Servers {
    /// All of them, with their tools as they were when somebody last reached them.
    pub list: Arc<dyn Fn() -> Result<Vec<Service>, OsError> + Send + Sync>,
    /// Adds what the person pasted: an address, a command, or the JSON from the page of a server. Reaches and
    /// starts nothing. Returns the new ids.
    pub add: Way<Vec<String>>,
    /// Takes a server away and forgets all its secrets.
    pub remove: Way<()>,
    /// Brings the last one with this id back, without its secrets. A program needs a new yes.
    pub restore: Way<()>,
    /// Looks for a word in the public list.
    pub find: Way<Vec<FoundServer>>,
}
