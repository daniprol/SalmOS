//! The JSON of both providers, without a network.

use super::*;
use crate::brain_http::conversation::{Call, from_history};

const BOTH: [Provider; 2] = [Provider::Anthropic, Provider::OpenAiCompatible];

fn call(name: &str, input: Value) -> Call {
    Call { id: "c1".into(), name: name.into(), input }
}

#[test]
fn anthropic_caches_the_fixed_part_and_the_end_of_the_conversation() {
    let body = Provider::Anthropic
        .architect_body(&config(Provider::Anthropic), &[json!({ "role": "user", "content": "x" })]);
    assert_eq!(body["model"], "claude-opus-5-6");
    assert_eq!(body["max_tokens"], 16_000);
    assert_eq!(body["tools"][0]["input_schema"]["type"], "object");
    assert_eq!(body["system"][0]["cache_control"]["type"], "ephemeral");
    assert_eq!(body["cache_control"]["type"], "ephemeral");
    assert_eq!(body["messages"][0]["content"], "x");
}

#[test]
fn openai_gets_the_system_prompt_as_a_message_and_the_tools_as_functions() {
    let provider = Provider::OpenAiCompatible;
    let body =
        provider.architect_body(&config(provider), &[json!({ "role": "user", "content": "x" })]);
    assert_eq!(body["messages"][0], json!({ "role": "system", "content": "You are SalmOS." }));
    assert_eq!(body["messages"][1]["content"], "x");
    assert_eq!(body["tools"][0]["function"]["name"], "inspect_ui");
    assert_eq!(body["tools"][0]["function"]["parameters"]["type"], "object");
}

#[test]
fn history_becomes_pairs_of_calls_and_results() {
    let history = vec![
        (inspect("notes"), ToolResult::ok(json!({ "text": "hi" }))),
        (ToolCall::RunCommand { command: "ls".into() }, ToolResult::error("not allowed")),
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

    let messages = from_history(Provider::OpenAiCompatible, &request, "Hello".into()).unwrap();
    let function = &messages[1]["tool_calls"][0]["function"];
    assert_eq!(function["arguments"], r#"{"window_id":"notes"}"#);
    assert_eq!(
        messages[2],
        json!({ "role": "tool", "tool_call_id": "call_0", "content": r#"{"text":"hi"}"# })
    );
    assert_eq!(messages[4]["content"], "Error: not allowed");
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
    assert_eq!(answer.message, json!({ "role": "assistant", "content": content }));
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
    let error = Provider::OpenAiCompatible.read_answer(&cut_off).unwrap_err().to_string();
    assert!(error.contains("max_tokens"), "{error}");
}

#[test]
fn openai_arguments_that_are_not_json_are_reported_and_not_repeated() {
    let answer = Provider::OpenAiCompatible
        .read_answer(&json!({ "choices": [{ "finish_reason": "stop", "message": {
            "content": null,
            "tool_calls": [{ "id": "c1", "function": { "name": "inspect_ui", "arguments": "{oops" } }]
        } }] }))
        .unwrap();
    assert!(answer.calls[0].to_tool_call().is_err());
    assert_eq!(answer.message["tool_calls"][0]["function"]["arguments"], "{}");
}

#[test]
fn the_bouncer_asks_for_the_decision_schema() {
    let schemas = BOTH.map(|provider| {
        let body = provider.bouncer_body(&config(provider), "an event");
        assert_eq!(body["model"], "claude-haiku-5-5");
        let anthropic = &body["output_config"]["format"]["schema"];
        let openai = &body["response_format"]["json_schema"]["schema"];
        if anthropic.is_null() { openai.clone() } else { anthropic.clone() }
    });
    assert_eq!(schemas[0], schemas[1]);
    assert_eq!(schemas[0]["properties"]["decision"]["enum"][1], "SHOW_GHOST_HINT");
}

#[test]
fn a_decision_can_have_text_around_it_but_no_empty_fields() {
    let wake = bouncer::read_decision(
        "Sure!\n```json\n{\"decision\":\"WAKE_LLM\",\"prompt\":\"Fix it\",\"label\":\"\"}\n```",
    );
    assert_eq!(wake, Ok(BouncerDecision::WakeLlm { prompt: "Fix it".into() }));
    for bad in ["", "}{", "IGNORE", r#"{"decision":"SHOW_GHOST_HINT","label":"","msg_type":"a"}"#] {
        assert!(bouncer::read_decision(bad).is_err(), "{bad}");
    }
}

#[test]
fn debug_output_hides_the_key() {
    let text = format!("{:?}", config(Provider::Anthropic));
    assert!(text.contains("(hidden)") && !text.contains("sk-secret"), "{text}");
}
