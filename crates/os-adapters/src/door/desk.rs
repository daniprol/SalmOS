//! What an agent finds behind the door: a few tools of SalmOS over MCP. It carries nothing out itself. Each call goes to the harness, which
//! knows what the person gave to this agent.
//!
//! The person may need long for an answer, and programs give up on a tool after a minute. So a call that takes longer says that
//! it waits, and the tool `wait` gets its result later.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use os_core::{CallerNews, HearCaller, ToolCall, ToolResult};
use rmcp::model::{
    CallToolRequestParams, CallToolResponse, CallToolResult, ContentBlock, Implementation,
    ListToolsResult, PaginatedRequestParams, ServerCapabilities, ServerConfig, Tool,
    ToolAnnotations,
};
use rmcp::service::RequestContext;
use rmcp::{ErrorData, RoleServer, ServerHandler};
use serde_json::{Value, json};
use tokio::sync::oneshot::{self, Receiver};

use crate::other_agents::offer::{GUIDE, for_program, offered};

/// Not `fs_ops`: SalmOS has all rights of the person, and an agent outside has files of its own. Not mail, the web or services
/// either, where a mistake can't be taken back.
const OFFERED: [&str; 4] = ["inspect_ui", "send_message", "hand_over", "patch_window"];
const DONE: &str = "done";
const WAIT: &str = "wait";
/// How many calls can wait at the same time.
const MAX_WAITING: usize = 8;

const ABOUT: &str = "The windows of the person's desktop, SalmOS. Begin with `inspect_ui` without `window_id`: the first call asks the \
                     person which windows you get. Read `guide` once before you change an app. Say what you did with `done`.";
const WAITS: &str = "SalmOS waits for the person, who has to answer a question there or has paused you. Tell them that. This call is not \
                     lost, so don't repeat it: `wait` gets its result";
const OVER: &str = "this did not happen. The person did not let you in, stopped you or closed the window. Ask them before you try \
                    anything else in SalmOS";

#[derive(Clone)]
pub struct Desk {
    tools: Arc<[Tool]>,
    guide: Arc<str>,
    /// How long a call waits.
    patience: Duration,
    line: Option<Line>,
}

/// To the harness, for one agent.
#[derive(Clone)]
struct Line {
    caller: u64,
    hear: HearCaller,
    /// The calls without a result, oldest first.
    waiting: Arc<Mutex<VecDeque<Receiver<ToolResult>>>>,
}

impl Desk {
    pub fn new(tools: &Value, guide: Arc<str>, patience: Duration) -> Self {
        let tools: Vec<Tool> = offered(tools, &OFFERED)
            .into_iter()
            .map(without_new_windows)
            .chain([
                tool(
                    DONE,
                    "Tells the person in one or two sentences what you did in SalmOS. Call it when you have finished what they \
                     asked for: then they see marks on what you changed, and can undo all of it in one step.",
                    json!({ "text": { "type": "string" } }),
                ),
                tool(
                    WAIT,
                    "Gets the result of the oldest call that waits for the person. Only for calls that said so.",
                    json!({}),
                ),
            ])
            .map(described)
            .collect();
        Desk { tools: tools.into(), guide, patience, line: None }
    }

    pub fn for_caller(self, caller: u64, hear: HearCaller) -> Self {
        Desk { line: Some(Line { caller, hear, waiting: Arc::default() }), ..self }
    }

    async fn call(&self, line: &Line, name: String, call: ToolCall) -> ToolResult {
        if line.waiting().len() >= MAX_WAITING {
            return ToolResult::error("too many calls wait already. Use `wait` first");
        }
        let (answer, result) = oneshot::channel();
        (line.hear)(CallerNews::Called {
            caller: line.caller,
            name,
            call: Box::new(call),
            // It fails when the agent is gone.
            answer: Box::new(move |result| drop(answer.send(result))),
        });
        self.result_of(line, result, VecDeque::push_back).await
    }

    async fn wait(&self, line: &Line) -> ToolResult {
        let oldest = line.waiting().pop_front();
        match oldest {
            // The others began later.
            Some(result) => self.result_of(line, result, VecDeque::push_front).await,
            None => ToolResult::error("no call waits"),
        }
    }

    /// `keep` puts it in the line when it takes too long.
    async fn result_of(
        &self,
        line: &Line,
        mut result: Receiver<ToolResult>,
        keep: fn(&mut VecDeque<Receiver<ToolResult>>, Receiver<ToolResult>),
    ) -> ToolResult {
        match tokio::time::timeout(self.patience, &mut result).await {
            Ok(result) => result.unwrap_or_else(|_| ToolResult::error(OVER)),
            Err(_) => {
                keep(&mut line.waiting(), result);
                ToolResult::ok(json!(WAITS))
            }
        }
    }
}

impl Line {
    fn waiting(&self) -> MutexGuard<'_, VecDeque<Receiver<ToolResult>>> {
        self.waiting.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl ServerHandler for Desk {
    fn get_info(&self) -> ServerConfig {
        let mut info = ServerConfig::new(ServerCapabilities::builder().enable_tools().build());
        info.server_info = Implementation::new("SalmOS", env!("CARGO_PKG_VERSION"));
        info.instructions = Some(ABOUT.into());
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
        context: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, ErrorData> {
        if request.name == GUIDE {
            return Ok(CallToolResult::success(vec![ContentBlock::text(&*self.guide)]).into());
        }
        let Some(line) = &self.line else { return Ok(for_program(ToolResult::error(OVER)).into()) };
        if request.name == WAIT {
            return Ok(for_program(self.wait(line).await).into());
        }
        let is_offered = self.tools.iter().any(|tool| tool.name == request.name);
        let mut input = json!(request.arguments.unwrap_or_default());
        input["tool"] = if request.name == DONE { json!("reply") } else { json!(request.name) };
        let result = match serde_json::from_value::<ToolCall>(input) {
            Ok(call) if is_offered => {
                // In the newer versions of MCP each call says it, and in the older ones only the first message.
                let says = context.meta.client_info();
                let said = || Some(context.peer.peer_info()?.client_info.clone());
                let name = says.or_else(said).as_ref().map(name_of).unwrap_or_default();
                self.call(line, name, call).await
            }
            Ok(_) => ToolResult::error("SalmOS has no such tool"),
            Err(error) => ToolResult::error(format!("this doesn't fit the tool: {error}")),
        };
        Ok(for_program(result).into())
    }
}

/// What the program calls itself, in the way that people know.
fn name_of(program: &Implementation) -> String {
    match program.name.as_str() {
        "claude-code" => "Claude Code".into(),
        "codex-mcp-client" => "Codex".into(),
        name => program.title.clone().unwrap_or_else(|| name.into()),
    }
}

fn tool(name: &'static str, about: &'static str, fields: Value) -> Tool {
    let needed: Vec<&String> =
        fields.as_object().into_iter().flatten().map(|(name, _)| name).collect();
    let schema = json!({ "type": "object", "properties": fields, "required": needed });
    Tool::new(name, about, Arc::new(schema.as_object().cloned().unwrap_or_default()))
}

/// Programs ask the person before a tool that could do harm, and don't know what SalmOS does about that: files change only
/// after its own question, everything else can be undone, and nothing leaves the computer. So they need no second question.
fn described(tool: Tool) -> Tool {
    let only_looks = [GUIDE, "inspect_ui", WAIT].contains(&&*tool.name);
    let hints = ToolAnnotations::new().read_only(only_looks).destructive(false).open_world(false);
    tool.with_annotations(hints)
}

/// An agent outside only changes the apps that are open.
fn without_new_windows(mut tool: Tool) -> Tool {
    let mut schema = (*tool.input_schema).clone();
    if let Some(fields) = schema.get_mut("properties").and_then(Value::as_object_mut) {
        fields.remove("new_window");
    }
    tool.input_schema = Arc::new(schema);
    tool
}
