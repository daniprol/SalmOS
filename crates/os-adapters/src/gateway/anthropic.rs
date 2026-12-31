//! The JSON of the Anthropic Messages API.
//! See <https://platform.claude.com/docs/en/api/messages>.

use os_core::{OsError, ToolResult, tr, tr_with};
use serde_json::{Value, json};

use super::conversation::Call;
use super::provider::{Answer, Provider, Tokens, count, result_text};
use super::{GatewayConfig, Question, pictures, quick};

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
///
/// Without `display`, the thinking is empty. The summary costs nothing extra.
pub(super) fn architect_body(
    config: &GatewayConfig,
    model: &str,
    effort: Option<&str>,
    messages: &[Value],
) -> Value {
    let mut body = json!({
        "model": model,
        "max_tokens": config.room(effort),
        "thinking": { "type": "adaptive", "display": "summarized" },
        "output_config": { "effort": effort },
        "cache_control": { "type": "ephemeral" },
        "tools": config.tools,
        "system": [{
            "type": "text",
            "text": config.system_prompt,
            "cache_control": { "type": "ephemeral" }
        }],
        "messages": messages
    });
    // Haiku has no other model that answers for it.
    if !model.starts_with("claude-haiku") {
        body["fallbacks"] = json!("default");
    }
    body
}

/// Without this field, the input of a call only arrives when a whole value is ready, and the code of
/// an app is one value. Then nobody but us checks that the input is JSON.
pub(super) fn stream_inputs(body: &mut Value) {
    for tool in body["tools"].as_array_mut().into_iter().flatten() {
        tool["eager_input_streaming"] = json!(true);
    }
}

/// Thinking stays on, because the model can skip it for easy questions by itself.
pub(super) fn quick_body(config: &GatewayConfig, question: &Question) -> Value {
    json!({
        "model": question.model,
        "max_tokens": question.room,
        "output_config": {
            "effort": question.effort,
            "format": { "type": "json_schema", "schema": quick::schema(question.form) }
        },
        "system": [{
            "type": "text",
            "text": (config.quick_prompt)(question.about),
            "cache_control": { "type": "ephemeral" }
        }],
        "messages": [{ "role": "user", "content": question.content(Provider::Anthropic) }]
    })
}

pub(super) fn read_answer(response: &Value) -> Result<Answer, OsError> {
    let problem = match response["stop_reason"].as_str() {
        Some("tool_use" | "end_turn" | "stop_sequence") => None,
        Some("refusal") => {
            let category = response["stop_details"]["category"].as_str().unwrap_or("no category");
            Some(tr_with(
                "the model declined this request ({category})",
                &[("category", &category)],
            ))
        }
        Some("max_tokens") => Some(tr("the answer was longer than max_tokens allows").into()),
        Some(other) => Some(format!("the model stopped early: {other}")),
        None => Some("the answer has no stop_reason".into()),
    };
    if let Some(problem) = problem {
        return Err(OsError::Brain(problem));
    }

    let blocks = without_abandoned(response["content"].as_array().cloned().unwrap_or_default());
    let of_type = |kind: &'static str| blocks.iter().filter(move |block| block["type"] == kind);
    let calls = of_type("tool_use")
        .map(|block| {
            let field = |name: &str| block[name].as_str().unwrap_or_default().to_string();
            Call::new(field("id"), field("name"), block["input"].clone())
        })
        .collect();
    let text = last_text(&blocks);
    // All blocks go back as they came, because the thinking blocks are signed. Only an input that is
    // no JSON would be rejected.
    let mut content = blocks;
    for block in content.iter_mut().filter(|block| block["type"] == "tool_use") {
        if !block["input"].is_object() {
            block["input"] = json!({ "INVALID_JSON": block["input"] });
        }
    }
    Ok(Answer { messages: vec![json!({ "role": "assistant", "content": content })], calls, text })
}

/// When a safety filter stops a model in the middle of a stream, its blocks stay before the
/// `fallback` block. The next model knows only their text, so the calls must not run, and Anthropic
/// wants neither them nor the thinking back.
fn without_abandoned(mut blocks: Vec<Value>) -> Vec<Value> {
    let fallback = blocks.iter().rposition(|block| block["type"] == "fallback").unwrap_or(0);
    let mut place = 0;
    blocks.retain(|block| {
        place += 1;
        place > fallback || block["type"] == "text" || block["type"] == "fallback"
    });
    blocks
}

/// The last text is the answer. After a `fallback` block, the next model goes on with the text of the
/// one before.
fn last_text(blocks: &[Value]) -> String {
    let mut text = String::new();
    let mut goes_on = false;
    for block in blocks {
        if block["type"] == "fallback" {
            goes_on = true;
        } else if let Some(new) = block["text"].as_str() {
            if !goes_on {
                text.clear();
            }
            text.push_str(new);
            goes_on = false;
        }
    }
    text
}

/// When a safety filter stops the first model, another one goes on. Then `iterations` has what each
/// of them used, and `usage` itself only the last.
pub(super) fn read_tokens(response: &Value, asked: &str) -> Vec<Tokens> {
    let usage = &response["usage"];
    let answered = response["model"].as_str().unwrap_or(asked);
    match usage["iterations"].as_array().map(Vec::as_slice) {
        None | Some([]) => vec![tokens(usage, answered)],
        Some(attempts) => {
            let attempt = |usage: &Value| {
                let is_fallback = usage["type"] == "fallback_message";
                let model = usage["model"].as_str();
                tokens(usage, model.unwrap_or(if is_fallback { answered } else { asked }))
            };
            attempts.iter().map(attempt).collect()
        }
    }
}

/// `input_tokens` leaves out what has to do with the cache.
fn tokens(usage: &Value, model: &str) -> Tokens {
    let cached = count(usage, "/cache_read_input_tokens");
    let cache_write = count(usage, "/cache_creation_input_tokens");
    Tokens {
        model: model.into(),
        input: count(usage, "/input_tokens") + cached + cache_write,
        cached,
        cache_write,
        output: count(usage, "/output_tokens"),
    }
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
            let text = result_text(result);
            let content = if result.pictures.is_empty() {
                json!(text)
            } else {
                let mut content = vec![pictures::text(Provider::Anthropic, &text)];
                let seen = result.pictures.iter().map(AsRef::as_ref);
                content.extend(pictures::blocks(Provider::Anthropic, seen));
                json!(content)
            };
            json!({
                "type": "tool_result",
                "tool_use_id": id,
                "content": content,
                "is_error": !result.ok
            })
        })
        .collect();
    vec![json!({ "role": "user", "content": blocks })]
}
