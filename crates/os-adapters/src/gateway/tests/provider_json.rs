//! The JSON of all providers, without a network.

use super::quick::Question;
use super::*;
use crate::gateway::conversation::{Call, from_history};

fn call(name: &str, input: Value) -> Call {
    Call::new("c1".into(), name.into(), input)
}

fn body(provider: Provider, model: &str) -> Value {
    let messages = [json!({ "role": "user", "content": "x" })];
    let config = config(provider);
    let (_, effort) = config.worker(false);
    provider.architect_body(&config, model, effort, &messages)
}

#[test]
fn anthropic_caches_the_fixed_part_and_the_end_of_the_conversation() {
    let body = body(Provider::Anthropic, "claude-opus-5-6");
    assert_eq!(body["model"], "claude-opus-5-6");
    assert_eq!(body["max_tokens"], 16_000);
    assert_eq!(body["tools"][0]["input_schema"]["type"], "object");
    assert_eq!(body["system"][0]["cache_control"]["type"], "ephemeral");
    assert_eq!(body["cache_control"]["type"], "ephemeral");
    assert_eq!(body["messages"][0]["content"], "x");
    assert_eq!(body["fallbacks"], "default");
}

#[test]
fn haiku_has_no_fallback() {
    assert!(body(Provider::Anthropic, "claude-haiku-5-5")["fallbacks"].is_null());
}

#[test]
fn the_chat_format_has_the_system_prompt_as_a_message_and_the_tools_as_functions() {
    let body = body(Provider::OwnServer, "qwen");
    assert_eq!(body["messages"][0], json!({ "role": "system", "content": "You are SalmOS." }));
    assert_eq!(body["messages"][1]["content"], "x");
    assert_eq!(body["tools"][0]["function"]["name"], "inspect_ui");
    assert_eq!(body["tools"][0]["function"]["parameters"]["type"], "object");
}

#[test]
fn openai_keeps_nothing_and_sends_its_thinking_back_encrypted() {
    let body = body(Provider::OpenAi, "gpt-6.2-sol");
    assert_eq!(body["store"], false);
    assert_eq!(body["instructions"], "You are SalmOS.");
    assert_eq!(body["input"][0]["content"], "x");
    assert_eq!(body["tools"][0]["name"], "inspect_ui");
    assert_eq!(body["tools"][0]["parameters"]["type"], "object");

    let output = json!([
        { "type": "reasoning", "id": "rs_1", "summary": [], "encrypted_content": "abc" },
        { "type": "function_call", "call_id": "c1", "name": "inspect_ui",
          "arguments": "{\"window_id\":\"notes\"}" }
    ]);
    let response = json!({ "status": "completed", "output": output });
    let answer = Provider::OpenAi.read_answer(&response).unwrap();
    assert_eq!(json!(answer.messages), output);
    assert_eq!(answer.calls[0].to_tool_call(), Ok(inspect("notes")));
}

#[test]
fn gemini_gets_its_signatures_back() {
    let extra = json!({ "google": { "thought_signature": "abc" } });
    let response = json!({ "choices": [{ "finish_reason": "tool_calls", "message": {
        "tool_calls": [{
            "id": "c1", "extra_content": extra,
            "function": { "name": "inspect_ui", "arguments": "{}" }
        }]
    } }] });
    let answer = Provider::Gemini.read_answer(&response).unwrap();
    assert_eq!(answer.messages[0]["tool_calls"][0]["extra_content"], extra);

    let history = vec![(inspect("notes"), ToolResult::ok("hi"))];
    let rebuilt = |provider| from_history(provider, &request(history.clone()), "Hello".into());
    let extra = &rebuilt(Provider::Gemini).unwrap()[1]["tool_calls"][0]["extra_content"];
    assert_eq!(extra["google"]["thought_signature"], "skip_thought_signature_validator");
    let other = &rebuilt(Provider::OwnServer).unwrap()[1]["tool_calls"][0];
    assert!(other["extra_content"].is_null());
}

#[test]
fn history_becomes_pairs_of_calls_and_results() {
    let history = vec![
        (inspect("notes"), ToolResult::ok(json!({ "text": "hi" }))),
        (
            ToolCall::RunCommand { command: "ls".into(), network: false },
            ToolResult::error("not allowed"),
        ),
    ];
    let request = request(history);

    let messages = from_history(Provider::Anthropic, &request, "Hello".into()).unwrap();
    assert_eq!(messages[0], json!({ "role": "user", "content": "Hello" }));
    assert_eq!(
        messages[1]["content"],
        json!([{
            "type": "tool_use", "id": "call_0", "name": "inspect_ui",
            "input": { "window_id": "notes" }
        }])
    );
    assert_eq!(
        messages[4],
        json!({ "role": "user", "content": [{
            "type": "tool_result", "tool_use_id": "call_1", "content": "not allowed",
            "is_error": true
        }] })
    );

    let messages = from_history(Provider::OwnServer, &request, "Hello".into()).unwrap();
    let function = &messages[1]["tool_calls"][0]["function"];
    assert_eq!(function["arguments"], r#"{"window_id":"notes"}"#);
    assert_eq!(
        messages[2],
        json!({ "role": "tool", "tool_call_id": "call_0", "content": r#"{"text":"hi"}"# })
    );
    assert_eq!(messages[4]["content"], "Error: not allowed");

    let messages = from_history(Provider::OpenAi, &request, "Hello".into()).unwrap();
    assert_eq!(messages[1]["arguments"], r#"{"window_id":"notes"}"#);
    assert_eq!(
        messages[4],
        json!({
            "type": "function_call_output", "call_id": "call_1", "output": "Error: not allowed"
        })
    );
}

#[test]
fn a_tool_call_error_tells_the_model_what_to_change() {
    let good = call("inspect_ui", json!({ "window_id": "notes" }));
    assert_eq!(good.to_tool_call(), Ok(inspect("notes")));

    let unknown = call("open_door", json!({})).to_tool_call().unwrap_err();
    assert!(unknown.contains("unknown variant `open_door`, expected one of `inspect_ui`"));
    let incomplete = call("run_command", json!({})).to_tool_call().unwrap_err();
    assert!(incomplete.contains("missing field `command`"), "{incomplete}");
    let text = call("run_command", json!("ls")).to_tool_call().unwrap_err();
    assert!(text.contains("must be a JSON object"), "{text}");
}

#[test]
fn anthropic_thinking_goes_back_unchanged_and_is_not_the_answer() {
    let content = json!([
        { "type": "thinking", "thinking": "", "signature": "abc" },
        { "type": "text", "text": "Let me look." },
        { "type": "tool_use", "id": "toolu_1", "name": "inspect_ui", "input": {} }
    ]);
    let answer = Provider::Anthropic
        .read_answer(&json!({ "stop_reason": "tool_use", "content": content }))
        .unwrap();
    assert_eq!(answer.messages, [json!({ "role": "assistant", "content": content })]);
    assert_eq!(answer.text, "Let me look.");
    assert_eq!(answer.calls.len(), 1);
}

#[test]
fn refused_and_cut_off_answers_are_errors() {
    let anthropic = |response| Provider::Anthropic.read_answer(&response).unwrap_err().to_string();
    let refused = json!({
        "stop_reason": "refusal", "stop_details": { "category": "cyber" }, "content": []
    });
    assert!(anthropic(refused).contains("declined this request (cyber)"));
    // Half a tool call must never run.
    let cut_off = json!({ "stop_reason": "max_tokens", "content": [
        { "type": "tool_use", "id": "a", "name": "run_command", "input": { "command": "rm" } }
    ] });
    assert!(anthropic(cut_off).contains("max_tokens"));

    let cut_off = json!({ "choices": [{ "finish_reason": "length", "message": {} }] });
    let error = Provider::OwnServer.read_answer(&cut_off).unwrap_err().to_string();
    assert!(error.contains("max_tokens"), "{error}");

    let openai = |response| Provider::OpenAi.read_answer(&response).unwrap_err().to_string();
    let cut_off = json!({
        "status": "incomplete", "incomplete_details": { "reason": "max_output_tokens" },
        "output": [{ "type": "function_call", "call_id": "a", "name": "run_command" }]
    });
    assert!(openai(cut_off).contains("max_tokens"));
    let refused = json!({ "status": "completed", "output": [
        { "type": "message", "content": [{ "type": "refusal", "refusal": "No." }] }
    ] });
    assert!(openai(refused).contains("declined this request: No."));
}

#[test]
fn arguments_that_are_not_json_are_reported_and_not_repeated() {
    let answer = Provider::OwnServer
        .read_answer(&json!({ "choices": [{ "finish_reason": "stop", "message": {
            "content": null,
            "tool_calls": [{ "id": "c1", "function": { "name": "inspect_ui", "arguments": "{oops" } }]
        } }] }))
        .unwrap();
    assert!(answer.calls[0].to_tool_call().is_err());
    assert_eq!(answer.messages[0]["tool_calls"][0]["function"]["arguments"], "{}");
}

#[test]
fn every_provider_gets_the_same_schema_for_quick_questions() {
    let schemas = [
        (Provider::Anthropic, "/output_config/format/schema"),
        (Provider::OpenAi, "/text/format/schema"),
        (Provider::Gemini, "/response_format/json_schema/schema"),
        (Provider::OwnServer, "/response_format/json_schema/schema"),
    ]
    .map(|(provider, place)| {
        let config = config(provider);
        let [window, letter] = [Quick::Window, Quick::Letter].map(|about| {
            provider.quick_body(&config, &Question::new(&config, about, &json!({}), &[]))
        });
        assert_eq!((&window["model"], &letter["model"]), (&json!("large"), &json!("small")));
        window.pointer(place).cloned().unwrap()
    });
    assert!(schemas.iter().all(|schema| *schema == schemas[0]));
    // OpenAI and Azure refuse a schema with a field that can be missing, or an object with free fields.
    let changes = quick::schema(Quick::GoOn.form());
    let inside = |schema: &Value, list: &str| schema["properties"][list]["items"].clone();
    let [idea, line] = [inside(&schemas[0], "ideas"), inside(&changes, "lines")];
    let entry = inside(&changes, "entries");
    let cells = quick::schema(Quick::Fill.form());
    let row = inside(&cells, "cells");
    for object in [&schemas[0], &changes, &cells, &idea, &line, &entry, &row] {
        let fields = object["properties"].as_object().unwrap();
        let required = object["required"].as_array().unwrap();
        assert_eq!(
            (&object["additionalProperties"], fields.len()),
            (&json!(false), required.len())
        );
        assert!(fields.keys().all(|name| required.contains(&json!(name))));
    }
}

#[test]
fn ideas_can_have_text_around_them() {
    let ideas = quick::read(
        Quick::Window,
        "Sure!\n```json\n{\"ideas\":[{\"label\":\"Fix it\",\"msg_type\":\"fix\",\"payload\":\"\"}]}\n```",
    );
    assert_eq!(ideas.unwrap().ideas()[0].label, "Fix it");
    for bad in ["", "}{", "NONE", r#"{"ideas":[{"label":"","msg_type":"a"}]}"#] {
        assert!(quick::read(Quick::Window, bad).is_err(), "{bad}");
    }
}

#[test]
fn debug_output_has_no_key() {
    let text = format!("{:?}", config(Provider::Anthropic));
    assert!(text.contains("base_url") && !text.contains("sk-secret"), "{text}");
}

#[test]
fn the_input_includes_the_cache_for_every_provider() {
    let tokens = |input, cached, cache_write, output| Tokens {
        model: "m".into(),
        input,
        cached,
        cache_write,
        output,
    };
    let anthropic = json!({ "usage": {
        "input_tokens": 10, "cache_read_input_tokens": 70, "cache_creation_input_tokens": 20,
        "output_tokens": 5
    } });
    let openai = json!({ "usage": {
        "input_tokens": 100, "output_tokens": 5,
        "input_tokens_details": { "cached_tokens": 70, "cache_write_tokens": 20 }
    } });
    // This server counts the thinking only in the total.
    let gemini = json!({ "model": "models/m", "usage": {
        "prompt_tokens": 100, "completion_tokens": 2, "total_tokens": 105,
        "prompt_tokens_details": { "cached_tokens": 70 }
    } });
    assert_eq!(Provider::Anthropic.read_tokens(&anthropic, "m"), [tokens(100, 70, 20, 5)]);
    assert_eq!(Provider::OpenAi.read_tokens(&openai, "m"), [tokens(100, 70, 20, 5)]);
    assert_eq!(Provider::Gemini.read_tokens(&gemini, "m"), [tokens(100, 70, 0, 5)]);
    assert_eq!(Provider::OwnServer.read_tokens(&json!({}), "m"), [tokens(0, 0, 0, 0)]);
}

#[test]
fn a_fallback_is_counted_for_both_models() {
    let response = json!({ "model": "claude-opus-4-8", "usage": {
        "input_tokens": 100, "output_tokens": 7,
        "iterations": [
            { "type": "message", "input_tokens": 100, "output_tokens": 1 },
            { "type": "fallback_message", "input_tokens": 100, "output_tokens": 7 }
        ]
    } });
    let tokens = Provider::Anthropic.read_tokens(&response, "claude-opus-5-6");
    let models: Vec<_> = tokens.iter().map(|it| (it.model.as_str(), it.output)).collect();
    assert_eq!(models, [("claude-opus-5-6", 1), ("claude-opus-4-8", 7)]);
}
