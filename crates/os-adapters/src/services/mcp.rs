//! One call of a tool over MCP, the Model Context Protocol, in its version of 2026-07-28. Since that
//! version a call is one request without anything before it:
//! <https://modelcontextprotocol.io/specification/2026-07-28/basic/transports/streamable-http>.
//!
//! SalmOS never asks a server what tools it has, because it has a list of its own.

use std::time::Duration;

use base64::Engine;
use base64::prelude::BASE64_STANDARD;
use os_core::{OsError, Service, ServiceTool};
use serde_json::{Value, json};

use super::presentable;
use crate::http::{client, is_unheard, no_answer};

const VERSION: &str = "2026-07-28";
const TIMEOUT: Duration = Duration::from_secs(60);
/// Much more than the OS passes on, because a server can pack the same answer in twice.
const MAX_BYTES: u64 = 8 * 1024 * 1024;

/// Why a call has no result.
#[derive(Debug, PartialEq)]
pub enum Problem {
    /// The service doesn't know the key, so it did nothing.
    KeyRefused,
    /// The key may not do this.
    NoRight,
    Other(String),
}

impl Problem {
    pub fn in_words(self, service: &Service) -> OsError {
        let name = &service.name;
        OsError::Web(match self {
            Problem::KeyRefused => format!(
                "{name} doesn't accept the key or the sign-in any more. The person can renew it in \
                 Settings, on the page Connections"
            ),
            Problem::NoRight => format!(
                "{name} says that your key or sign-in has no right to do this. The person can change \
                 that in Settings, on the page Connections"
            ),
            Problem::Other(text) => text,
        })
    }
}

/// Uses a tool once. It is never repeated after an error, because it could have worked all the same.
pub fn call(
    service: &Service,
    tool: &ServiceTool,
    arguments: &Value,
    key: &str,
) -> Result<Value, Problem> {
    let answer = post(service, tool, arguments, key);
    answer.map_err(|problem| match problem {
        Problem::Other(text) => Problem::Other(presentable(&text, &[key])),
        problem => problem,
    })
}

fn post(
    service: &Service,
    tool: &ServiceTool,
    arguments: &Value,
    key: &str,
) -> Result<Value, Problem> {
    let url = &service.address;
    let mut request = client(url)
        .post(url)
        .config()
        .timeout_global(Some(TIMEOUT))
        .build()
        .header("authorization", format!("Bearer {key}"))
        .header("accept", "application/json, text/event-stream")
        .header("mcp-protocol-version", VERSION)
        .header("mcp-method", "tools/call")
        .header("mcp-name", tool.name());
    for (name, value) in &service.headers {
        request = request.header(name, value);
    }
    for name in &service.in_header {
        if let Some(value) = arguments.get(name).filter(|value| !value.is_null()) {
            request = request.header(format!("mcp-param-{name}"), header_value(value));
        }
    }
    let unsure = |error: &ureq::Error| {
        let text = no_answer(url, error);
        Problem::Other(match (tool.only_reads, is_unheard(error)) {
            (false, false) => format!("{text}. Look at {} whether it worked", service.name),
            _ => text,
        })
    };
    let mut response = request.send_json(body(tool, arguments)).map_err(|error| unsure(&error))?;
    let status = response.status().as_u16();
    let is_stream = response.body().mime_type().is_some_and(|it| it.contains("event-stream"));
    let text = response.body_mut().with_config().limit(MAX_BYTES).read_to_string();
    match status {
        401 => return Err(Problem::KeyRefused),
        403 => return Err(Problem::NoRight),
        _ => {}
    }
    let text = text.map_err(|error| unsure(&error))?;
    let message = if is_stream { last_message(&text) } else { serde_json::from_str(&text).ok() };
    let message = message.filter(|it| it["result"].is_object() || it["error"].is_object());
    let message = message.ok_or_else(|| {
        let start = text.trim();
        Problem::Other(format!("{} gave no proper answer (HTTP {status}): {start}", service.name))
    })?;
    read(service, &message)
}

fn body(tool: &ServiceTool, arguments: &Value) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "tools/call",
        "params": {
            "name": tool.name(),
            "arguments": arguments,
            "_meta": {
                "io.modelcontextprotocol/protocolVersion": VERSION,
                "io.modelcontextprotocol/clientCapabilities": {},
                "io.modelcontextprotocol/clientInfo": {
                    "name": "SalmOS",
                    "version": env!("CARGO_PKG_VERSION"),
                },
            },
        },
    })
}

/// A value in a header. What a header can't carry goes there in base64, as the protocol wants it.
fn header_value(value: &Value) -> String {
    let text = value.as_str().map_or_else(|| value.to_string(), String::from);
    let is_plain = text.chars().all(|it| it == ' ' || it.is_ascii_graphic())
        && text.trim() == text
        && !text.starts_with("=?base64?");
    if is_plain { text } else { format!("=?base64?{}?=", BASE64_STANDARD.encode(text)) }
}

/// The answer in a stream of server-sent events. Before it there can be news about the progress.
fn last_message(text: &str) -> Option<Value> {
    let text = text.replace("\r\n", "\n");
    let messages = text.split("\n\n").filter_map(|event| {
        let data = event.lines().filter_map(|line| line.strip_prefix("data:"));
        let data: Vec<&str> = data.map(|line| line.strip_prefix(' ').unwrap_or(line)).collect();
        serde_json::from_str::<Value>(&data.join("\n")).ok()
    });
    messages.filter(|message| message["id"] == 1).last()
}

/// What a tool said: data if it has some, and else its texts.
fn read(service: &Service, message: &Value) -> Result<Value, Problem> {
    if let Some(error) = message.get("error").filter(|error| error.is_object()) {
        let text = error["message"].as_str().unwrap_or("it gives no reason");
        return Err(Problem::Other(format!("{}: {text}", service.name)));
    }
    let result = &message["result"];
    // Some servers name a kind of result that they made up, which can only mean trouble.
    if !matches!(result["resultType"].as_str(), None | Some("complete")) {
        let text = "wants to know more before it does this, and SalmOS can't answer it";
        return Err(Problem::Other(format!("{} {text}", service.name)));
    }
    let parts = result["content"].as_array().into_iter().flatten();
    let mut parts: Vec<Value> = parts.map(content).collect();
    if result["isError"] == true {
        let text = |part: &Value| part.as_str().map_or_else(|| part.to_string(), String::from);
        let text = parts.iter().map(text).collect::<Vec<_>>().join(" ");
        return Err(Problem::Other(format!("{}: {text}", service.name)));
    }
    if let Some(data) = result.get("structuredContent").filter(|data| !data.is_null()) {
        return Ok(data.clone());
    }
    Ok(if parts.len() == 1 { parts.remove(0) } else { Value::Array(parts) })
}

/// One part of an answer. A text is often JSON.
fn content(part: &Value) -> Value {
    match part["type"].as_str().unwrap_or_default() {
        "text" => {
            let text = part["text"].as_str().unwrap_or_default();
            let data = serde_json::from_str(text).ok();
            data.filter(|it: &Value| it.is_object() || it.is_array()).unwrap_or_else(|| text.into())
        }
        "resource" => match part["resource"]["text"].as_str() {
            Some(text) => text.into(),
            None => "(a file that is not text)".into(),
        },
        "resource_link" => part["uri"].clone(),
        kind => format!("({kind}, which SalmOS can't show)").into(),
    }
}
