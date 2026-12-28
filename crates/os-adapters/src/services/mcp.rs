//! One call of a tool over MCP, the Model Context Protocol, in its version of 2026-07-28. Since that
//! version a call is one request without anything before it:
//! <https://modelcontextprotocol.io/specification/2026-07-28/basic/transports/streamable-http>.
//!
//! SalmOS never asks a server what tools it has, because it has a list of its own.

use std::io::{self, BufRead, BufReader};
use std::time::Duration;

use base64::Engine;
use base64::prelude::BASE64_STANDARD;
use os_core::{OsError, Service, ServiceTool, tr, tr_with};
use serde_json::{Value, json};

use crate::http::{client, is_unheard, no_answer, without_secrets};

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
            Problem::KeyRefused => tr_with(
                "{name} doesn't accept the key or the sign-in any more. The person can renew it in \
                 the App drawer, under Connections",
                &[("name", &name)],
            ),
            Problem::NoRight => tr_with(
                "{name} says that your key or sign-in has no right to do this. The person can change \
                 that in the App drawer, under Connections",
                &[("name", &name)],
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
    match post(service, tool, arguments, key) {
        Ok(answer) => Ok(without(answer, key)),
        Err(Problem::Other(text)) => Err(Problem::Other(without_secrets(&text, &[key]))),
        Err(problem) => Err(problem),
    }
}

fn post(
    service: &Service,
    tool: &ServiceTool,
    arguments: &Value,
    key: &str,
) -> Result<Value, Problem> {
    let request = request_for(service, tool, arguments, key);
    let response =
        request.send_json(body(tool, arguments)).map_err(|error| unsure(service, tool, &error))?;
    let message = read_message(service, tool, response)?;
    read(service, &message)
}

/// The request with all its headers, still without its body.
fn request_for(
    service: &Service,
    tool: &ServiceTool,
    arguments: &Value,
    key: &str,
) -> ureq::RequestBuilder<ureq::typestate::WithBody> {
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
    request
}

/// The JSON-RPC message in the answer, as JSON or in a stream of events.
fn read_message(
    service: &Service,
    tool: &ServiceTool,
    mut response: ureq::http::Response<ureq::Body>,
) -> Result<Value, Problem> {
    let status = response.status().as_u16();
    let is_stream = response.body().mime_type().is_some_and(|it| it.contains("event-stream"));
    match status {
        401 => return Err(Problem::KeyRefused),
        403 => return Err(Problem::NoRight),
        _ => {}
    }
    let body = response.body_mut().with_config().limit(MAX_BYTES);
    let message: Option<Value>;
    // What the person sees of the answer when it has no message.
    let shown: String;
    if is_stream {
        let read = read_stream(BufReader::new(body.reader()));
        message = read.map_err(|error| unsure(service, tool, &error.into()))?;
        shown = "nothing in its stream".into();
    } else {
        let text = body.read_to_string().map_err(|error| unsure(service, tool, &error))?;
        message = serde_json::from_str(&text).ok();
        shown = text;
    }
    let message = message.filter(|it| it["result"].is_object() || it["error"].is_object());
    let Some(message) = message else {
        let start = shown.trim();
        return Err(Problem::Other(tr_with(
            "{service} gave no proper answer (HTTP {status}): {start}",
            &[("service", &service.name), ("status", &status), ("start", &start)],
        )));
    };
    Ok(message)
}

/// The call failed on the way. A tool that changes something may have worked all the same, unless the server
/// surely never heard of it.
fn unsure(service: &Service, tool: &ServiceTool, error: &ureq::Error) -> Problem {
    let text = no_answer(&service.address, error);
    if tool.only_reads || is_unheard(error) {
        return Problem::Other(text);
    }
    Problem::Other(tr_with(
        "{problem}. Look at {service} whether it worked",
        &[("problem", &text), ("service", &service.name)],
    ))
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

/// The answer in a stream of server-sent events. Before it there can be news about the progress, and
/// after it the server may keep the stream open.
fn read_stream(stream: impl BufRead) -> io::Result<Option<Value>> {
    let answer =
        |data: &str| serde_json::from_str::<Value>(data).ok().filter(|message| message["id"] == 1);
    let mut data = String::new();
    for line in stream.lines() {
        let line = line?;
        if let Some(part) = line.strip_prefix("data:") {
            data += part.strip_prefix(' ').unwrap_or(part);
            data.push('\n');
        } else if line.is_empty() {
            if let Some(message) = answer(&data) {
                return Ok(Some(message));
            }
            data.clear();
        }
    }
    Ok(answer(&data))
}

/// The answer without the key, should a server repeat it.
pub(crate) fn without(answer: Value, key: &str) -> Value {
    let text = answer.to_string();
    if key.is_empty() || !text.contains(key) {
        return answer;
    }
    serde_json::from_str(&text.replace(key, "(hidden)")).unwrap_or_default()
}

/// What a tool said: data if it has some, and else its texts.
fn read(service: &Service, message: &Value) -> Result<Value, Problem> {
    if let Some(error) = message.get("error").filter(|error| error.is_object()) {
        let text = error["message"].as_str().unwrap_or(tr("it gives no reason"));
        return Err(Problem::Other(format!("{}: {text}", service.name)));
    }
    read_result(&service.name, &message["result"]).map_err(Problem::Other)
}

/// What is in the result of a tool, or why it did not work.
pub(crate) fn read_result(service: &str, result: &Value) -> Result<Value, String> {
    // Some servers name a kind of result that they made up, which can only mean trouble.
    if !matches!(result["resultType"].as_str(), None | Some("complete")) {
        return Err(tr_with(
            "{service} wants to know more before it does this, and SalmOS can't answer it",
            &[("service", &service)],
        ));
    }
    let parts = result["content"].as_array().into_iter().flatten();
    let mut parts: Vec<Value> = parts.map(content).collect();
    if result["isError"] == true {
        let text = |part: &Value| part.as_str().map_or_else(|| part.to_string(), String::from);
        let text = parts.iter().map(text).collect::<Vec<_>>().join(" ");
        return Err(format!("{service}: {text}"));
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
