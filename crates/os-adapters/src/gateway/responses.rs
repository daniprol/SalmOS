//! The JSON of the OpenAI Responses API, at OpenAI itself and at Azure.
//! See <https://developers.openai.com/api/docs/guides/migrate-to-responses>.

use os_core::{OsError, ToolResult, tr, tr_with};
use serde_json::{Value, json};

use super::conversation::{Call, read_arguments};
use super::provider::{Answer, Provider, Tokens, count, marked_text};
use super::{GatewayConfig, Question, pictures, quick};

/// OpenAI must not keep the conversation (`store`). The thinking comes back encrypted, and goes
/// with the next request.
pub(super) fn architect_body(
    config: &GatewayConfig,
    model: &str,
    effort: Option<&str>,
    input: &[Value],
) -> Value {
    let tools = config.tools.as_array().into_iter().flatten().map(|tool| {
        json!({
            "type": "function",
            "name": tool["name"],
            "description": tool["description"],
            "parameters": tool["input_schema"],
            "strict": false // Strict tools know no optional fields.
        })
    });
    json!({
        "model": model,
        "store": false,
        "max_output_tokens": config.room(effort),
        "reasoning": { "effort": effort },
        "instructions": config.system_prompt,
        "tools": tools.collect::<Vec<_>>(),
        "input": input
    })
}

pub(super) fn quick_body(config: &GatewayConfig, question: &Question) -> Value {
    json!({
        "model": question.model,
        "store": false,
        "max_output_tokens": question.room,
        "reasoning": { "effort": question.effort },
        "text": { "format": {
            "type": "json_schema", "name": "answer", "strict": true, "schema": quick::schema(question.form)
        } },
        "instructions": (config.quick_prompt)(question.about),
        "input": [{ "role": "user", "content": question.content(Provider::OpenAi) }]
    })
}

pub(super) fn read_answer(response: &Value) -> Result<Answer, OsError> {
    let problem = match response["status"].as_str() {
        Some("completed") => None,
        Some("incomplete") => match response["incomplete_details"]["reason"].as_str() {
            Some("max_output_tokens") => {
                Some(tr("the answer was longer than max_tokens allows").to_string())
            }
            reason => Some(format!("the model stopped early: {}", reason.unwrap_or("no reason"))),
        },
        _ => {
            let reason = response["error"]["message"].as_str().unwrap_or("it gave no reason");
            Some(tr_with("the model did not finish: {reason}", &[("reason", &reason)]))
        }
    };
    if let Some(problem) = problem {
        return Err(OsError::Brain(problem));
    }

    let output = response["output"].as_array().cloned().unwrap_or_default();
    let of_type = |kind: &'static str| output.iter().filter(move |item| item["type"] == kind);
    let parts = || of_type("message").filter_map(|item| item["content"].as_array()).flatten();
    if let Some(refusal) = parts().find_map(|part| part["refusal"].as_str()) {
        return Err(OsError::Brain(tr_with(
            "the model declined this request: {refusal}",
            &[("refusal", &refusal)],
        )));
    }
    let text = parts().filter_map(|part| part["text"].as_str()).next_back().unwrap_or_default();
    let calls = of_type("function_call")
        .map(|item| {
            let field = |name: &str| item[name].as_str().unwrap_or_default().to_string();
            Call::new(field("call_id"), field("name"), read_arguments(&item["arguments"]))
        })
        .collect();
    Ok(Answer { calls, text: text.into(), messages: output })
}

pub(super) fn read_tokens(response: &Value, asked: &str) -> Tokens {
    let usage = &response["usage"];
    Tokens {
        model: response["model"].as_str().unwrap_or(asked).into(),
        input: count(usage, "/input_tokens"),
        cached: count(usage, "/input_tokens_details/cached_tokens"),
        cache_write: count(usage, "/input_tokens_details/cache_write_tokens"),
        output: count(usage, "/output_tokens"),
    }
}

pub(super) fn call_messages(calls: &[Call]) -> Vec<Value> {
    let item = |call: &Call| {
        json!({
            "type": "function_call",
            "call_id": call.id,
            "name": call.name,
            "arguments": call.arguments()
        })
    };
    calls.iter().map(item).collect()
}

pub(super) fn result_messages(results: &[(String, ToolResult)]) -> Vec<Value> {
    let item = |(id, result): &(String, ToolResult)| {
        let text = marked_text(result);
        let output = if result.pictures.is_empty() {
            json!(text)
        } else {
            let mut output = vec![pictures::text(Provider::OpenAi, &text)];
            let seen = result.pictures.iter().map(AsRef::as_ref);
            output.extend(pictures::blocks(Provider::OpenAi, seen));
            json!(output)
        };
        json!({ "type": "function_call_output", "call_id": id, "output": output })
    };
    results.iter().map(item).collect()
}
