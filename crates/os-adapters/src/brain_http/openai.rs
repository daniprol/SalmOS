//! The JSON of the OpenAI chat format, as Ollama, LM Studio and many other servers speak it.

use os_core::{OsError, ToolResult};
use serde_json::{Value, json};

use super::conversation::Call;
use super::provider::{Answer, result_text};
use super::{HttpBrainConfig, bouncer};

pub(super) fn headers(api_key: Option<&str>) -> Vec<(&'static str, String)> {
    api_key.map(|key| ("authorization", format!("Bearer {key}"))).into_iter().collect()
}

pub(super) fn architect_body(config: &HttpBrainConfig, messages: &[Value]) -> Value {
    let tools: Vec<Value> = config
        .tools
        .as_array()
        .into_iter()
        .flatten()
        .map(|tool| {
            json!({
                "type": "function",
                "function": {
                    "name": tool["name"],
                    "description": tool["description"],
                    "parameters": tool["input_schema"]
                }
            })
        })
        .collect();
    let mut all_messages = vec![json!({ "role": "system", "content": config.system_prompt })];
    all_messages.extend_from_slice(messages);
    json!({
        "model": config.architect_model,
        "max_tokens": config.max_tokens,
        "tools": tools,
        "messages": all_messages
    })
}

pub(super) fn bouncer_body(config: &HttpBrainConfig, question: &str) -> Value {
    json!({
        "model": config.bouncer_model,
        "max_tokens": bouncer::MAX_TOKENS,
        "response_format": {
            "type": "json_schema",
            "json_schema": { "name": "decision", "strict": true, "schema": bouncer::schema() }
        },
        "messages": [
            { "role": "system", "content": config.bouncer_prompt },
            { "role": "user", "content": question }
        ]
    })
}

pub(super) fn read_answer(response: &Value) -> Result<Answer, OsError> {
    let choice = &response["choices"][0];
    if !choice["message"].is_object() {
        return Err(OsError::Brain("the answer has no message".into()));
    }
    // Some servers say `stop` even when there are tool calls, so only the bad reasons count.
    match choice["finish_reason"].as_str() {
        Some("length") => {
            return Err(OsError::Brain("the answer was longer than max_tokens allows".into()));
        }
        Some("content_filter") => {
            return Err(OsError::Brain("the server's filter stopped the answer".into()));
        }
        _ => {}
    }
    if let Some(refusal) = choice["message"]["refusal"].as_str() {
        return Err(OsError::Brain(format!("the model declined this request: {refusal}")));
    }

    let text = choice["message"]["content"].as_str().unwrap_or_default();
    let calls: Vec<Call> = choice["message"]["tool_calls"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|call| Call {
            id: call["id"].as_str().unwrap_or_default().into(),
            name: call["function"]["name"].as_str().unwrap_or_default().into(),
            input: read_arguments(&call["function"]["arguments"]),
        })
        .collect();
    Ok(Answer { message: call_message(text, &calls), calls, text: text.into() })
}

/// The arguments are JSON inside a string. Invalid JSON stays a string, which no tool accepts.
fn read_arguments(arguments: &Value) -> Value {
    arguments
        .as_str()
        .and_then(|text| serde_json::from_str(text).ok())
        .unwrap_or_else(|| arguments.clone())
}

pub(super) fn call_message(text: &str, calls: &[Call]) -> Value {
    let mut message = json!({ "role": "assistant", "content": text });
    if !calls.is_empty() {
        message["tool_calls"] = calls.iter().map(call_json).collect();
    }
    message
}

fn call_json(call: &Call) -> Value {
    // Servers read the arguments again, and some fail on anything but an object.
    let arguments = if call.input.is_object() { call.input.to_string() } else { "{}".into() };
    json!({
        "id": call.id,
        "type": "function",
        "function": { "name": call.name, "arguments": arguments }
    })
}

pub(super) fn result_messages(results: &[(String, ToolResult)]) -> Vec<Value> {
    results
        .iter()
        .map(|(id, result)| {
            let text = result_text(result);
            let content = if result.ok { text } else { format!("Error: {text}") };
            json!({ "role": "tool", "tool_call_id": id, "content": content })
        })
        .collect()
}
