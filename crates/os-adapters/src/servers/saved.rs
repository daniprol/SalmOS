//! The servers that the person added, in the file `servers.json` beside the keys. No secret is in it: a value that is one
//! has a hole there, and what belongs into the hole is with the keys.

use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use os_core::{Added, OsError, Said, ServerValue, Service, ServiceTool, SignIn, tr};
use serde::{Deserialize, Serialize};

use crate::secrets::{Keys, write_private};

/// What people see in the place of a secret.
const DOTS: &str = "•••";
/// How many removed servers Undo can bring back.
const MAX_REMOVED: usize = 20;

/// A text with at most one secret in it, such as `Bearer •••`.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Value {
    pub before: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hole: Option<Hole>,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub after: String,
}

/// The place of a secret.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Hole {
    /// What the person calls it, such as `API_KEY`.
    pub label: String,
    /// The name of the key that fills it. Empty until the server has an id.
    #[serde(default)]
    pub key: String,
    /// What the person pasted for it. Never in the file.
    #[serde(skip)]
    pub secret: Option<String>,
}

impl Value {
    pub fn plain(text: &str) -> Self {
        Value { before: text.into(), ..Value::default() }
    }

    pub fn shown(&self) -> String {
        let dots = if self.hole.is_some() { DOTS } else { "" };
        format!("{}{dots}{}", self.before, self.after)
    }

    /// The whole text, for the server alone.
    pub fn filled(&self, keys: &Keys) -> Result<String, OsError> {
        let Some(hole) = &self.hole else { return Ok(self.before.clone()) };
        let secret = keys.read(&hole.key)?;
        let secret = secret.ok_or_else(|| OsError::Web(tr("a value is missing").into()))?;
        Ok(format!("{}{secret}{}", self.before, self.after))
    }
}

/// How a server is reached.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Way {
    Address { url: Value, headers: Vec<(String, Value)>, client: Option<Value> },
    Program { command: String, arguments: Vec<Value>, variables: Vec<(String, Value)> },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Server {
    pub id: String,
    pub name: String,
    pub way: Way,
    /// The person said yes to this program.
    #[serde(default)]
    pub may_start: bool,
    /// People sign in there with their web browser.
    #[serde(default)]
    pub signs_in: bool,
    /// `None` until somebody reached it.
    #[serde(default)]
    pub tools: Option<Vec<ServiceTool>>,
}

impl Server {
    fn values(&self) -> Vec<&Value> {
        match &self.way {
            Way::Address { url, headers, client } => {
                let headers = headers.iter().map(|(_, value)| value);
                std::iter::once(url).chain(headers).chain(client).collect()
            }
            Way::Program { arguments, variables, .. } => {
                arguments.iter().chain(variables.iter().map(|(_, value)| value)).collect()
            }
        }
    }

    pub fn values_mut(&mut self) -> Vec<&mut Value> {
        match &mut self.way {
            Way::Address { url, headers, client } => {
                let headers = headers.iter_mut().map(|(_, value)| value);
                std::iter::once(url).chain(headers).chain(client).collect()
            }
            Way::Program { arguments, variables, .. } => {
                arguments.iter_mut().chain(variables.iter_mut().map(|(_, it)| it)).collect()
            }
        }
    }

    pub fn holes(&self) -> impl Iterator<Item = &Hole> {
        self.values().into_iter().filter_map(|value| value.hole.as_ref())
    }

    /// Whether the person has a key for it. Then there is no page to sign in on.
    pub fn has_key(&self) -> bool {
        let client = match &self.way {
            Way::Address { client, .. } => client.as_ref().and_then(|client| client.hole.as_ref()),
            Way::Program { .. } => None,
        };
        self.holes().any(|hole| Some(hole) != client)
    }

    /// The server lets in only clients that it knows, so the person has to make one there and enter its id.
    pub fn ask_for_client(&mut self) {
        let key = format!("{}client", Self::key_prefix(&self.id));
        if let Way::Address { client, .. } = &mut self.way {
            let hole = Hole { label: "Client ID".into(), key, secret: None };
            *client = Some(Value { hole: Some(hole), ..Value::default() });
        }
    }

    /// Where the keys of this server begin.
    pub fn key_prefix(id: &str) -> String {
        format!("server.{id}.")
    }

    /// The name of what a sign-in gave.
    pub fn sign_in_key(&self) -> String {
        format!("{}sign_in", Self::key_prefix(&self.id))
    }

    /// The address or the whole command, without its secrets. The names of the variables belong to it.
    pub fn place(&self) -> String {
        match &self.way {
            Way::Address { url, .. } => url.shown(),
            Way::Program { command, arguments, variables } => {
                let variables = variables.iter().map(|(name, value)| match value.hole {
                    Some(_) => format!("{name}={DOTS}"),
                    None => format!("{name}={}", quoted(&value.shown())),
                });
                let arguments = arguments.iter().map(|value| quoted(&value.shown()));
                variables.chain([quoted(command)]).chain(arguments).collect::<Vec<_>>().join(" ")
            }
        }
    }

    /// The same for the rest of SalmOS. `keys` are the names of the keys that are there.
    pub fn as_service(&self, keys: &[String]) -> Service {
        let value = |hole: &Hole| ServerValue {
            key: hole.key.clone(),
            label: hole.label.clone(),
            is_there: keys.contains(&hole.key),
        };
        let is_signed_in = keys.contains(&self.sign_in_key());
        let added = Added {
            place: self.place(),
            is_program: matches!(self.way, Way::Program { .. }),
            may_start: self.may_start,
            values: self.holes().map(value).collect(),
            wants_sign_in: self.signs_in && !is_signed_in,
            is_signed_in,
            was_reached: self.tools.is_some(),
        };
        Service {
            id: self.id.clone(),
            name: self.name.clone(),
            about: String::new(),
            address: String::new(),
            sign_in: SignIn::Added(added),
            headers: Vec::new(),
            in_header: Vec::new(),
            tools: self.tools.clone().unwrap_or_default(),
        }
    }

    /// A tool as the server describes it, with a `version` that stands for all of that.
    pub fn tool(
        &self,
        name: &str,
        about: &str,
        only_reads: Option<bool>,
        schema: serde_json::Value,
    ) -> ServiceTool {
        use sha2::{Digest, Sha256};
        let all = serde_json::json!([self.id, self.place(), name, about, only_reads, schema]);
        let digest = Sha256::digest(all.to_string().as_bytes());
        let version = digest.iter().take(16).map(|byte| format!("{byte:02x}")).collect();
        ServiceTool {
            id: format!("{}.{name}", self.id),
            about: about.into(),
            arguments: String::new(),
            only_reads: false,
            scope: String::new(),
            said: Some(Said {
                only_reads: only_reads == Some(true),
                changes: only_reads == Some(false),
                schema,
                version,
            }),
        }
    }
}

/// A word of a command as a person would type it.
fn quoted(word: &str) -> String {
    let is_plain = |it: char| it.is_alphanumeric() || "-_./:@=+,%~•".contains(it);
    if !word.is_empty() && word.chars().all(is_plain) {
        return word.into();
    }
    format!("'{}'", word.replace('\'', "'\\''"))
}

/// The file.
pub struct Shelf {
    path: PathBuf,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Contents {
    servers: Vec<Server>,
    /// The last ones that the person took away, for Undo. Their secrets are gone.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    removed: Vec<Server>,
}

impl Shelf {
    pub fn beside(keys: &Keys) -> Self {
        Shelf { path: keys.folder().join("servers.json") }
    }

    pub fn load(&self) -> Result<Vec<Server>, OsError> {
        self.read().map(|contents| contents.servers)
    }

    pub fn save(&self, servers: Vec<Server>) -> Result<(), OsError> {
        let removed = self.read()?.removed;
        self.write(&Contents { servers, removed })
    }

    /// Takes a server away, and remembers it for Undo.
    pub fn put_aside(&self, id: &str) -> Result<(), OsError> {
        let mut contents = self.read()?;
        let place = contents.servers.iter().position(|server| server.id == id);
        let Some(place) = place else { return Ok(()) };
        let mut server = contents.servers.remove(place);
        server.may_start = false;
        contents.removed.retain(|old| old.id != id);
        contents.removed.push(server);
        let too_many = contents.removed.len().saturating_sub(MAX_REMOVED);
        contents.removed.drain(..too_many);
        self.write(&contents)
    }

    /// The other way round.
    pub fn bring_back(&self, id: &str) -> Result<(), OsError> {
        let mut contents = self.read()?;
        let place = contents.removed.iter().position(|server| server.id == id);
        let is_taken = contents.servers.iter().any(|server| server.id == id);
        let place = place.filter(|_| !is_taken);
        let place = place.ok_or_else(|| {
            OsError::Invalid(tr("this connection can't come back. Add it again").into())
        })?;
        let server = contents.removed.remove(place);
        contents.servers.push(server);
        self.write(&contents)
    }

    fn read(&self) -> Result<Contents, OsError> {
        match fs::read_to_string(&self.path) {
            Ok(text) => serde_json::from_str(&text).map_err(|error| problem(&self.path, &error)),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(Contents::default()),
            Err(error) => Err(problem(&self.path, &error)),
        }
    }

    fn write(&self, contents: &Contents) -> Result<(), OsError> {
        let text = serde_json::to_vec_pretty(contents)?;
        write_private(&self.path, &text).map_err(|error| problem(&self.path, &error))
    }
}

fn problem(path: &Path, error: &dyn std::fmt::Display) -> OsError {
    OsError::Store(format!("{}: {error}", path.display()))
}
