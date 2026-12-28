//! One open connection to an added server, with the official library of the protocol, `rmcp`. It knows the protocol as it
//! is since 2026-07-28 and as it was before, which most servers still speak.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use os_core::{OsError, ServiceTool, tr};
use rmcp::model::{
    CallToolRequestParams, ClientCapabilities, ClientConfig, Implementation, ProtocolVersion,
};
use rmcp::service::{
    ClientLifecycleMode, ClientServiceExt, NotificationContext, RunningService, ServiceError,
};
use rmcp::transport::streamable_http_client::StreamableHttpClientTransportConfig;
use rmcp::transport::{AuthClient, StreamableHttpClientTransport};
use rmcp::{ClientHandler, RoleClient};
use serde_json::Value;
use tokio::time::timeout;
use ureq::http::{HeaderName, HeaderValue};

use super::Place;
use super::programs::{self, LastWords, Program};
use super::saved::{Server, Way};
use super::signing_in;
use super::trouble::{Trouble, bad, in_words, refused, whole_reason, without};
use crate::http::is_this_computer;
use crate::lock::lock;
use crate::services::mcp::without as hide;

/// The first start of a program can load it from the web.
const START: Duration = Duration::from_secs(120);
const CALL: Duration = Duration::from_secs(120);
/// More tools than that nobody looks through.
const MAX_TOOLS: usize = 200;
const MAX_ABOUT: usize = 2_000;
const MAX_SCHEMA: usize = 20_000;
/// Much more than the OS passes on.
const MAX_ANSWER: usize = 8 * 1024 * 1024;

/// SalmOS as a client. It offers a server nothing: no files, no model and no questions to the person.
struct Listener {
    tools_changed: Arc<AtomicBool>,
}

impl ClientHandler for Listener {
    fn get_info(&self) -> ClientConfig {
        let own = Implementation::new("SalmOS", env!("CARGO_PKG_VERSION"));
        ClientConfig::new(ClientCapabilities::default(), own)
    }

    async fn on_tool_list_changed(&self, _: NotificationContext<RoleClient>) {
        self.tools_changed.store(true, Ordering::Relaxed);
    }
}

pub struct Session {
    service: RunningService<RoleClient, Listener>,
    tools_changed: Arc<AtomicBool>,
    /// Only of a program.
    words: Option<LastWords>,
    /// What must never be in an error or an answer.
    secrets: Vec<String>,
    /// What it was opened with.
    made_for: MadeFor,
    tools: Mutex<Vec<ServiceTool>>,
}

/// The way to the server, its values, and whether somebody is signed in there.
type MadeFor = (Way, Vec<Option<String>>, bool);

fn made_for(server: &Server, place: &Place) -> Result<MadeFor, OsError> {
    let values = server.holes().map(|hole| place.keys.read(&hole.key)).collect::<Result<_, _>>()?;
    let is_signed_in = place.keys.read(&server.sign_in_key())?.is_some();
    Ok((server.way.clone(), values, is_signed_in))
}

impl Session {
    pub async fn open(server: &Server, place: &Place) -> Result<Session, Trouble> {
        let made_for = made_for(server, place)?;
        let secrets: Vec<String> = made_for.1.iter().flatten().cloned().collect();
        let opened = Box::pin(timeout(START, Self::connect(server, place, made_for))).await;
        let opened = opened.unwrap_or_else(|_| {
            Err(Trouble::Other(tr("there was no answer for two minutes").into()))
        });
        opened.map_err(|trouble| without(trouble, &secrets))
    }

    async fn connect(
        server: &Server,
        place: &Place,
        made_for: MadeFor,
    ) -> Result<Session, Trouble> {
        let tools_changed = Arc::new(AtomicBool::new(false));
        let listener = Listener { tools_changed: tools_changed.clone() };
        let mode = ClientLifecycleMode::Auto {
            preferred_versions: vec![ProtocolVersion::V_2026_07_28],
            legacy_version: None,
        };
        let (service, words) = match &server.way {
            Way::Program { command, arguments, variables } => {
                let fill = |value: &super::saved::Value| value.filled(&place.keys);
                let variables =
                    variables.iter().map(|(name, value)| Ok((name.clone(), fill(value)?)));
                let program = Program {
                    command: command.clone(),
                    arguments: arguments.iter().map(fill).collect::<Result<_, _>>()?,
                    variables: variables.collect::<Result<_, OsError>>()?,
                };
                let (process, words) = programs::start(&program, &place.workspace)?;
                let service = listener.serve_with_lifecycle(process, mode).await;
                let service = match service {
                    Ok(service) => service,
                    Err(error) => return Err(refused(&error, Some(words.all().await))),
                };
                (service, Some(words))
            }
            Way::Address { url, headers, .. } => {
                let url = url.filled(&place.keys)?;
                let mut all = HashMap::new();
                for (name, value) in headers {
                    let mut value =
                        HeaderValue::from_str(&value.filled(&place.keys)?).map_err(bad)?;
                    value.set_sensitive(true);
                    all.insert(HeaderName::from_bytes(name.as_bytes()).map_err(bad)?, value);
                }
                let mut config = StreamableHttpClientTransportConfig::with_uri(url.clone());
                config = config.custom_headers(all).max_json_response_size(MAX_ANSWER);
                let client = client(&url)?;
                let service = match signing_in::known(server, &url, place).await? {
                    Some(manager) => {
                        let client = AuthClient::new(client, manager);
                        let transport = StreamableHttpClientTransport::with_client(client, config);
                        listener.serve_with_lifecycle(transport, mode).await
                    }
                    None => {
                        let transport = StreamableHttpClientTransport::with_client(client, config);
                        listener.serve_with_lifecycle(transport, mode).await
                    }
                };
                (service.map_err(|error| refused(&error, None))?, None)
            }
        };
        // A short value such as `on` is no secret, and would be hidden in the middle of words.
        let secrets = made_for.1.iter().flatten().filter(|it| it.len() >= 6).cloned().collect();
        let tools = Mutex::default();
        let session = Session { service, tools_changed, words, secrets, made_for, tools };
        *lock(&session.tools) = session.read_tools(server).await?;
        Ok(session)
    }

    async fn read_tools(&self, server: &Server) -> Result<Vec<ServiceTool>, Trouble> {
        let listed = self.service.peer().list_all_tools().await;
        let listed = match listed {
            Ok(listed) => listed,
            Err(error) => return Err(self.trouble(&error).await),
        };
        // An id with other letters could not be told from something else.
        let is_letter = |it: char| it.is_ascii_alphanumeric() || "_-.".contains(it);
        let is_id = |name: &str| (1..=64).contains(&name.len()) && name.chars().all(is_letter);
        let tools = listed.iter().filter(|tool| is_id(&tool.name)).take(MAX_TOOLS).map(|tool| {
            let about = tool.description.as_deref().or(tool.title.as_deref()).unwrap_or_default();
            let about: String = about.trim().chars().take(MAX_ABOUT).collect();
            let claim = tool.annotations.as_ref().and_then(|it| it.read_only_hint);
            let schema = Value::Object((*tool.input_schema).clone());
            let schema = if schema.to_string().len() > MAX_SCHEMA { Value::Null } else { schema };
            server.tool(&tool.name, &about, claim, schema)
        });
        Ok(tools.collect())
    }

    /// Reads the tools again when the server said that they are different now. Returns whether that was so.
    pub async fn look_again(&self, server: &Server) -> Result<bool, Trouble> {
        if !self.tools_changed.swap(false, Ordering::Relaxed) {
            return Ok(false);
        }
        let tools = self.read_tools(server).await?;
        *lock(&self.tools) = tools;
        Ok(true)
    }

    pub fn tools(&self) -> Vec<ServiceTool> {
        lock(&self.tools).clone()
    }

    /// Whether it is still open, and the person has changed nothing about the server since.
    pub fn is_good(&self, server: &Server, place: &Place) -> bool {
        !self.is_over() && made_for(server, place).is_ok_and(|now| now == self.made_for)
    }

    pub fn is_over(&self) -> bool {
        self.service.is_closed() || self.service.is_transport_closed()
    }

    /// Uses a tool once. Never again after an error, because it could have worked all the same.
    pub async fn call(&self, tool: &ServiceTool, arguments: &Value) -> Result<Value, Trouble> {
        let arguments = arguments.as_object().cloned().unwrap_or_default();
        let request = CallToolRequestParams::new(tool.name().to_string()).with_arguments(arguments);
        let answer = match timeout(CALL, self.service.peer().call_tool(request)).await {
            Err(_) => Err(Trouble::Unsure(tr("there was no answer for two minutes").into())),
            // The server itself said no.
            Ok(Err(error @ ServiceError::McpError(_))) => Err(self.trouble(&error).await),
            Ok(Err(error)) => Err(match self.trouble(&error).await {
                Trouble::Other(why) => Trouble::Unsure(why),
                trouble => trouble,
            }),
            Ok(Ok(result)) => {
                serde_json::to_value(result).map_err(|error| Trouble::Other(error.to_string()))
            }
        };
        let mut answer = answer.map_err(|trouble| without(trouble, &self.secrets))?;
        for secret in &self.secrets {
            answer = hide(answer, secret);
        }
        Ok(answer)
    }

    async fn trouble(&self, error: &ServiceError) -> Trouble {
        if let Some(challenge) = error.auth_challenge() {
            return Trouble::SignIn(Some(challenge.into()));
        }
        if whole_reason(error).contains("HTTP 401") {
            return Trouble::SignIn(None);
        }
        Trouble::Other(match (error, &self.words) {
            (ServiceError::McpError(error), _) => error.message.to_string(),
            (ServiceError::TransportClosed, Some(words)) => programs::ended(words.all().await),
            _ => in_words(error),
        })
    }
}

/// An HTTP client that goes only where the person sent it.
fn client(url: &str) -> Result<reqwest::Client, OsError> {
    let same_place = reqwest::redirect::Policy::custom(|attempt| {
        let is_same =
            attempt.previous().last().is_some_and(|it| it.origin() == attempt.url().origin());
        let keeps_message = matches!(attempt.status().as_u16(), 307 | 308);
        if is_same && keeps_message && attempt.previous().len() < 5 {
            attempt.follow()
        } else {
            attempt.stop()
        }
    });
    let mut client = reqwest::Client::builder().redirect(same_place);
    if is_this_computer(url) {
        client = client.no_proxy();
    }
    client.build().map_err(|error| OsError::Web(error.to_string()))
}
