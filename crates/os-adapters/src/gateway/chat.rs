//! The JSON of the OpenAI chat format, as Gemini, Ollama, LM Studio and many other servers speak it.
//!
//! Gemini signs its tool calls and rejects a conversation without the signatures. See
//! <https://ai.google.dev/gemini-api/docs/generate-content/thought-signatures>.

use os_core::{OsError, ToolResult, tr, tr_with};
use serde_json::{Value, json};

use super::conversation::{Call, read_arguments};
use super::provider::{Answer, Provider, Tokens, count, marked_text};
use super::{GatewayConfig, Question, pictures, quick};

/// Google's word for calls that Gemini did not make in this conversation.
const NO_SIGNATURE: &str = "skip_thought_signature_validator";

pub(super) fn headers(api_key: Option<&str>) -> Vec<(&'static str, String)> {
    api_key.map(|key| ("authorization", format!("Bearer {key}"))).into_iter().collect()
}

pub(super) fn architect_body(
    config: &GatewayConfig,
    model: &str,
    effort: Option<&str>,
    messages: &[Value],
) -> Value {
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
    let body = json!({
        "model": model,
        "max_tokens": config.room(effort),
        "tools": tools,
        "messages": all_messages
    });
    with_effort(body, effort)
}

/// Not every server knows the word, so it is only there when somebody wants it.
fn with_effort(mut body: Value, effort: Option<&str>) -> Value {
    if let Some(effort) = effort {
        body["reasoning_effort"] = effort.into();
    }
    body
}

pub(super) fn quick_body(config: &GatewayConfig, question: &Question) -> Value {
    let body = json!({
        "model": question.model,
        "max_tokens": question.room,
        "response_format": {
            "type": "json_schema",
            "json_schema": { "name": "answer", "strict": true, "schema": quick::schema(question.form) }
        },
        "messages": [
            { "role": "system", "content": (config.quick_prompt)(question.about) },
            { "role": "user", "content": question.content(config.provider) }
        ]
    });
    with_effort(body, question.effort)
}

pub(super) fn read_answer(response: &Value) -> Result<Answer, OsError> {
    let choice = &response["choices"][0];
    if !choice["message"].is_object() {
        return Err(OsError::Brain("the answer has no message".into()));
    }
    // Some servers say `stop` even when there are tool calls, so only the bad reasons count.
    match choice["finish_reason"].as_str() {
        Some("length") => {
            return Err(OsError::Brain(tr("the answer was longer than max_tokens allows").into()));
        }
        Some("content_filter") => {
            return Err(OsError::Brain(tr("the server's filter stopped the answer").into()));
        }
        _ => {}
    }
    if let Some(refusal) = choice["message"]["refusal"].as_str() {
        return Err(OsError::Brain(tr_with(
            "the model declined this request: {refusal}",
            &[("refusal", &refusal)],
        )));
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
            extra: call.get("extra_content").cloned(),
        })
        .collect();
    Ok(Answer { messages: vec![call_message(text, &calls)], calls, text: text.into() })
}

/// Some servers leave the thinking out of `completion_tokens`, but not out of the total.
pub(super) fn read_tokens(response: &Value, asked: &str) -> Tokens {
    let usage = &response["usage"];
    let input = count(usage, "/prompt_tokens");
    let rest = count(usage, "/total_tokens").saturating_sub(input);
    let model = response["model"].as_str().unwrap_or(asked);
    Tokens {
        model: model.trim_start_matches("models/").into(),
        input,
        cached: count(usage, "/prompt_tokens_details/cached_tokens"),
        cache_write: 0,
        output: count(usage, "/completion_tokens").max(rest),
    }
}

pub(super) fn call_message(text: &str, calls: &[Call]) -> Value {
    let mut message = json!({ "role": "assistant", "content": text });
    if !calls.is_empty() {
        message["tool_calls"] = calls.iter().map(call_json).collect();
    }
    message
}

fn call_json(call: &Call) -> Value {
    let mut json = json!({
        "id": call.id,
        "type": "function",
        "function": { "name": call.name, "arguments": call.arguments() }
    });
    if let Some(extra) = &call.extra {
        json["extra_content"] = extra.clone();
    }
    json
}

/// The same calls in a conversation that is written again from the history.
pub(super) fn without_signature(calls: &[Call]) -> Vec<Call> {
    let extra = json!({ "google": { "thought_signature": NO_SIGNATURE } });
    calls.iter().map(|call| Call { extra: Some(extra.clone()), ..call.clone() }).collect()
}

/// In this format a result can only be text. So all pictures come in a message of their own, after the results.
pub(super) fn result_messages(results: &[(String, ToolResult)]) -> Vec<Value> {
    let message = |(id, result): &(String, ToolResult)| json!({ "role": "tool", "tool_call_id": id, "content": marked_text(result) });
    let mut messages: Vec<Value> = results.iter().map(message).collect();
    let seen = results.iter().flat_map(|(_, result)| &result.pictures).map(AsRef::as_ref);
    let blocks = pictures::blocks(Provider::OwnServer, seen);
    if !blocks.is_empty() {
        messages.push(json!({ "role": "user", "content": blocks }));
    }
    messages
}
