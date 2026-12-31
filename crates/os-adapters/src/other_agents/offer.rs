//! Offers the windows and shared parts of SalmOS as an MCP server, to one program that works on one request. The
//! same server is for all of these programs.
//!
//! It carries nothing out itself: each call goes to the harness as a usual tool call, with the same rules. The
//! server listens only on this computer, and only for whoever knows the secret of this request.

use std::convert::Infallible;
use std::io;
use std::net::{Ipv4Addr, SocketAddr};
use std::sync::Arc;
use std::sync::mpsc::Sender;
use std::thread;

use aws_lc_rs::constant_time::verify_slices_are_equal;
use http_body_util::{BodyExt, Empty};
use hyper::body::Incoming;
use hyper::header::AUTHORIZATION;
use hyper::service::service_fn;
use hyper::{Request, Response, StatusCode};
use hyper_util::rt::{TokioExecutor, TokioIo};
use hyper_util::server::conn::auto;
use os_core::{OsError, ToolCall, ToolResult, tr_with};
use rmcp::model::{
    CallToolRequestParams, CallToolResponse, CallToolResult, ContentBlock, Implementation,
    ListToolsResult, PaginatedRequestParams, ServerCapabilities, ServerConfig, Tool,
};
use rmcp::service::RequestContext;
use rmcp::transport::streamable_http_server::session::local::LocalSessionManager;
use rmcp::transport::streamable_http_server::{StreamableHttpServerConfig, StreamableHttpService};
use rmcp::{ErrorData, RoleServer, ServerHandler};
use serde_json::{Value, json};
use tokio::net::TcpListener;
use tokio::sync::oneshot;
use tokio_util::sync::{CancellationToken, DropGuard};

use super::lines::Event;

/// The name of the server for the programs.
pub const NAME: &str = "salmos";
/// The tool that says how SalmOS works.
pub(crate) const GUIDE: &str = "guide";
/// The tools that such a program gets. It has its own ones for files, commands, plans and helpers, and what it says
/// at the end is its reply. `fs_ops` must never be here: SalmOS would open files with all rights of the person in a
/// folder where the program can put a link in the way at any moment.
const OFFERED: [&str; 11] = [
    "inspect_ui",
    "send_message",
    "hand_over",
    "patch_window",
    "schedule_event",
    "use_service",
    "find_tools",
    "use_skill",
    "read_page",
    "ask_people",
    "start_build",
];

/// A server that runs until this is dropped.
pub struct Offer {
    address: SocketAddr,
    secret: String,
    _runs: DropGuard,
}

impl Offer {
    /// Starts it. `tools` are those of the harness, `guide` is what their users have to know about SalmOS.
    pub fn start(tools: &Value, guide: String, events: Sender<Event>) -> Result<Offer, OsError> {
        let failed = |error: io::Error| {
            OsError::Brain(tr_with("SalmOS can't offer its windows: {error}", &[("error", &error)]))
        };
        let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build();
        let runtime = runtime.map_err(failed)?;
        let bound = runtime.block_on(TcpListener::bind((Ipv4Addr::LOCALHOST, 0)));
        let listener = bound.map_err(failed)?;
        let address = listener.local_addr().map_err(failed)?;
        let secret = secret()?;
        let stop = CancellationToken::new();
        let desk = Desk { tools: offered(tools, &OFFERED).into(), guide: guide.into(), events };
        let (key, stopped) = (format!("Bearer {secret}"), stop.clone());
        thread::spawn(move || runtime.block_on(serve(listener, desk, key, stopped)));
        Ok(Offer { address, secret, _runs: stop.drop_guard() })
    }

    /// How a program reaches it, in the words of ACP.
    pub fn for_program(&self) -> Value {
        let headers =
            [json!({ "name": "Authorization", "value": format!("Bearer {}", self.secret) })];
        let url = format!("http://{}/mcp", self.address);
        json!({ "type": "http", "name": NAME, "url": url, "headers": headers })
    }
}

pub(crate) fn secret() -> Result<String, OsError> {
    let mut bytes = [0; 32];
    aws_lc_rs::rand::fill(&mut bytes).map_err(|_| OsError::Brain("no secret".into()))?;
    Ok(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
}

async fn serve(listener: TcpListener, desk: Desk, key: String, stop: CancellationToken) {
    let config = StreamableHttpServerConfig::default().with_cancellation_token(stop.child_token());
    let sessions = Arc::new(LocalSessionManager::default());
    let service = StreamableHttpService::new(move || Ok(desk.clone()), sessions, config);
    let key: Arc<str> = key.into();
    loop {
        let stream = tokio::select! {
            () = stop.cancelled() => return,
            stream = listener.accept() => stream,
        };
        let Ok((stream, _)) = stream else { continue };
        let (service, key) = (service.clone(), key.clone());
        let answer = service_fn(move |request: Request<Incoming>| {
            let (service, is_known) = (service.clone(), knows(&request, &key));
            async move {
                if is_known {
                    return Ok::<_, Infallible>(service.handle(request).await);
                }
                let mut refused = Response::new(Empty::new().boxed());
                *refused.status_mut() = StatusCode::UNAUTHORIZED;
                Ok(refused)
            }
        });
        tokio::spawn(async move {
            let server = auto::Builder::new(TokioExecutor::new());
            // It fails when the program goes away, and that is fine.
            let _ = server.serve_connection(TokioIo::new(stream), answer).await;
        });
    }
}

/// Other programs on this computer could find the server too.
fn knows(request: &Request<Incoming>, key: &str) -> bool {
    let given = request.headers().get(AUTHORIZATION).map(|given| given.as_bytes());
    given.is_some_and(|given| verify_slices_are_equal(given, key.as_bytes()).is_ok())
}

/// What a program finds there.
#[derive(Clone)]
struct Desk {
    tools: Arc<[Tool]>,
    guide: Arc<str>,
    events: Sender<Event>,
}

impl ServerHandler for Desk {
    fn get_info(&self) -> ServerConfig {
        let mut info = ServerConfig::new(ServerCapabilities::builder().enable_tools().build());
        info.server_info = Implementation::new("SalmOS", env!("CARGO_PKG_VERSION"));
        info.instructions = Some(
            "The windows of the person's desktop, SalmOS. Read `guide` once before you change or make an app."
                .into(),
        );
        info
    }

    async fn list_tools(
        &self,
        _: Option<PaginatedRequestParams>,
        _: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, ErrorData> {
        Ok(ListToolsResult::with_all_items(self.tools.to_vec()))
    }

    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        _: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, ErrorData> {
        if request.name == GUIDE {
            return Ok(CallToolResult::success(vec![ContentBlock::text(&*self.guide)]).into());
        }
        let is_offered = self.tools.iter().any(|tool| tool.name == request.name);
        let mut input = json!(request.arguments.unwrap_or_default());
        input["tool"] = json!(request.name);
        let result = match serde_json::from_value::<ToolCall>(input) {
            Ok(call) if is_offered => self.ask(call).await,
            Ok(_) => ToolResult::error("SalmOS has no such tool"),
            Err(error) => ToolResult::error(format!("this doesn't fit the tool: {error}")),
        };
        Ok(for_program(result).into())
    }
}

impl Desk {
    /// Waits for the harness, and so for the person when they are asked. That can take long.
    async fn ask(&self, call: ToolCall) -> ToolResult {
        let (answer, result) = oneshot::channel();
        let sent = self.events.send(Event::Called(call, answer));
        let over = || ToolResult::error("the request is over");
        if sent.is_err() { over() } else { result.await.unwrap_or_else(|_| over()) }
    }
}

pub(crate) fn for_program(result: ToolResult) -> CallToolResult {
    let text = match result.output {
        Value::String(text) => text,
        output => output.to_string(),
    };
    let mut content = vec![ContentBlock::text(text)];
    for picture in &result.pictures {
        content.push(ContentBlock::text(picture.name.clone()));
        content.push(ContentBlock::image(picture.data.clone(), picture.kind.clone()));
    }
    if result.ok { CallToolResult::success(content) } else { CallToolResult::error(content) }
}

/// Those of `tools` with these names as MCP has them, with the one that explains SalmOS.
pub(crate) fn offered(tools: &Value, names: &[&str]) -> Vec<Tool> {
    let is_offered = |tool: &&Value| names.iter().any(|name| tool["name"] == *name);
    let known = tools.as_array().into_iter().flatten().filter(is_offered);
    let known = known.map(|tool| {
        let mut schema = tool["input_schema"].as_object().cloned().unwrap_or_default();
        // The program says its words at the end by itself.
        if let Some(fields) = schema.get_mut("properties").and_then(Value::as_object_mut) {
            fields.remove("reply");
        }
        let text = |name: &str| tool[name].as_str().unwrap_or_default().to_string();
        Tool::new(text("name"), text("description"), Arc::new(schema))
    });
    let nothing = json!({ "type": "object", "properties": {} });
    let about = "How SalmOS works, how to write its apps in Lua, and all widgets. Read it before `patch_window`, and \
                 when a tool did something else than you expected.";
    let guide = Tool::new(GUIDE, about, Arc::new(nothing.as_object().cloned().unwrap_or_default()));
    [guide].into_iter().chain(known).collect()
}
