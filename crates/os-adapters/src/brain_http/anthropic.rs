//! The JSON of the Anthropic Messages API.
//! See <https://platform.claude.com/docs/en/api/messages>.

use os_core::{OsError, ToolResult};
use serde_json::{Value, json};

use super::conversation::Call;
use super::provider::{Answer, result_text};
use super::{HttpBrainConfig, bouncer};

const API_VERSION: &str = "2026-10-21";

/// Lets another model answer when a safety filter stops the first one by mistake.
const FALLBACK_FEATURE: &str = "server-side-fallback-2026-07-01";

pub(super) fn headers(api_key: Option<&str>) -> Vec<(&'static str, String)> {
    let mut headers = vec![
        ("anthropic-version", API_VERSION.to_string()),
        ("anthropic-beta", FALLBACK_FEATURE.to_string()),
    ];
    headers.extend(api_key.map(|key| ("x-api-key", key.to_string())));
    headers
}

/// The first `cache_control` covers the tools and the system prompt, which are the same for all
/// tasks. The second one follows the end of the conversation.
pub(super) fn architect_body(config: &HttpBrainConfig, messages: &[Value]) -> Value {
    json!({
        "model": config.architect_model,
        "max_tokens": config.max_tokens,
        "thinking": { "type": "adaptive" },
        "output_config": { "effort": "medium" },
        "fallbacks": "default",
        "cache_control": { "type": "ephemeral" },
        "tools": config.tools,
        "system": [{
            "type": "text",
            "text": config.system_prompt,
            "cache_control": { "type": "ephemeral" }
        }],
        "messages": messages
    })
}

/// Thinking stays on, because the model can skip it for easy events by itself.
pub(super) fn bouncer_body(config: &HttpBrainConfig, question: &str) -> Value {
    json!({
        "model": config.bouncer_model,
        "max_tokens": bouncer::MAX_TOKENS,
        "output_config": {
            "effort": "low",
            "format": { "type": "json_schema", "schema": bouncer::schema() }
        },
        "system": [{
            "type": "text",
            "text": config.bouncer_prompt,
            "cache_control": { "type": "ephemeral" }
        }],
        "messages": [{ "role": "user", "content": question }]
    })
}

pub(super) fn read_answer(response: &Value) -> Result<Answer, OsError> {
    let problem = match response["stop_reason"].as_str() {
        Some("tool_use" | "end_turn" | "stop_sequence") => None,
        Some("refusal") => {
            let category = response["stop_details"]["category"].as_str().unwrap_or("no category");
            Some(format!("the model declined this request ({category})"))
        }
        Some("max_tokens") => Some("the answer was longer than max_tokens allows".into()),
        Some(other) => Some(format!("the model stopped early: {other}")),
        None => Some("the answer has no stop_reason".into()),
    };
    if let Some(problem) = problem {
        return Err(OsError::Brain(problem));
    }

    let blocks = response["content"].as_array().map(Vec::as_slice).unwrap_or_default();
    let of_type = |kind: &'static str| blocks.iter().filter(move |block| block["type"] == kind);
    let calls = of_type("tool_use")
        .map(|block| Call {
            id: block["id"].as_str().unwrap_or_default().into(),
            name: block["name"].as_str().unwrap_or_default().into(),
            input: block["input"].clone(),
        })
        .collect();
    let text =
        of_type("text").next_back().and_then(|block| block["text"].as_str()).unwrap_or_default();
    Ok(Answer {
        // All blocks go back as they came, because the thinking blocks are signed.
        message: json!({ "role": "assistant", "content": blocks }),
        calls,
        text: text.into(),
    })
}

pub(super) fn call_message(calls: &[Call]) -> Value {
    let blocks: Vec<Value> = calls
        .iter()
        .map(|call| {
            json!({ "type": "tool_use", "id": call.id, "name": call.name, "input": call.input })
        })
        .collect();
    json!({ "role": "assistant", "content": blocks })
}

/// All results of one answer have to be in the same message.
pub(super) fn result_messages(results: &[(String, ToolResult)]) -> Vec<Value> {
    let blocks: Vec<Value> = results
        .iter()
        .map(|(id, result)| {
            json!({
                "type": "tool_result",
                "tool_use_id": id,
                "content": result_text(result),
                "is_error": !result.ok
            })
        })
        .collect();
    vec![json!({ "role": "user", "content": blocks })]
}
