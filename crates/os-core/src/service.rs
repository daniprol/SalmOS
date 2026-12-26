//! Outside services with an account of the person, such as GitHub. SalmOS reaches them over MCP, the
//! Model Context Protocol.
//!
//! SalmOS has its own list of services and of their tools, in `os-engine/src/services/catalog.rs`. What a
//! server says about its tools counts for nothing: it could call a tool harmless that is not.

use std::sync::Arc;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::error::OsError;
use crate::settings::Connection;

/// A service that SalmOS knows.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Service {
    /// The first part of the ids of its tools, such as `github`.
    pub id: String,
    /// For people.
    pub name: String,
    /// What it is good for, in one line.
    pub about: String,
    /// Its MCP server.
    pub address: String,
    pub sign_in: SignIn,
    /// Headers that the server wants with every call, by name.
    pub headers: Vec<(String, String)>,
    /// Arguments that the server also wants in a header, see `x-mcp-header` in the protocol.
    pub in_header: Vec<String>,
    pub tools: Vec<ServiceTool>,
}

/// How the person lets SalmOS in.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SignIn {
    /// With a key that they make on a web page.
    Key {
        page: String,
        /// What to choose there, in one line.
        advice: String,
        /// A tool that needs no arguments, to see whether the key works.
        try_with: String,
    },
    /// On the page of the service, in their own web browser.
    Browser(OAuth),
}

/// Where and how to sign in with OAuth 2.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OAuth {
    /// The name of the key with the id and the secret of the person's own OAuth client. Services of the
    /// same company share it.
    pub client: String,
    /// The web page where people make this client.
    pub client_page: String,
    pub authorize: String,
    pub token: String,
}

/// One thing that a service can do.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ServiceTool {
    /// Such as `github.list_issues`.
    pub id: String,
    /// What it does, for people and for models.
    pub about: String,
    /// For models, such as `owner, repo, state?: OPEN|CLOSED`.
    pub arguments: String,
    /// It changes nothing, and nobody but the service sees what it asks for.
    pub only_reads: bool,
    /// The right that it needs, when the person signs in with [`SignIn::Browser`].
    pub scope: String,
}

impl Service {
    /// The name of its key or sign-in in [`crate::Secrets`]. Apart from the keys for language models.
    pub fn key_name(&self) -> String {
        format!("service.{}", self.id)
    }

    pub fn tool(&self, id: &str) -> Option<&ServiceTool> {
        self.tools.iter().find(|tool| tool.id == id)
    }
}

impl ServiceTool {
    /// The name that the server knows, such as `list_issues`.
    pub fn name(&self) -> &str {
        self.id.split_once('.').map_or(&self.id, |(_, name)| name)
    }
}

/// A service as the settings show it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ServiceInfo {
    pub service: Service,
    /// There is a key or a sign-in for it.
    pub is_connected: bool,
    /// What came of the last try to sign in.
    pub connection: Connection,
}

/// The way to the services. Both functions take as long as they need. The keys never leave them, and
/// no error has one in it.
#[derive(Clone)]
pub struct Services {
    pub call: CallService,
    pub sign_in: SignInTo,
}

/// Uses a tool: `call(service, tool, arguments)`. Never tries again on its own, because the first try could
/// have changed something.
pub type CallService =
    Arc<dyn Fn(&Service, &ServiceTool, &Value) -> Result<Value, OsError> + Send + Sync>;

/// Opens the web browser and waits until the person has signed in: `sign_in(service, scopes)`.
pub type SignInTo = Arc<dyn Fn(&Service, &[String]) -> Result<(), OsError> + Send + Sync>;
