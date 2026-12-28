//! Real answers of real servers, recorded by others: see `recorded/README.md`.

use super::stream::read;
use super::*;
use crate::gateway::failure::error_message;

/// What SalmOS makes of a recorded answer: its text, its calls, and the tokens that went in, came
/// from the cache and came out.
fn understood(provider: Provider, body: &str) -> (String, Vec<(String, Value)>, [u64; 3]) {
    let whole = serde_json::from_str(body).unwrap_or_else(|_| read(provider, body).0.unwrap());
    let tokens = &provider.read_tokens(&whole, "asked")[0];
    assert_ne!(tokens.model, "asked");
    let answer = provider.read_answer(&whole).unwrap();
    assert!(answer.calls.iter().all(|call| !call.id.is_empty()));
    let calls = answer.calls.into_iter().map(|call| (call.name, call.input)).collect();
    (answer.text, calls, [tokens.input, tokens.cached, tokens.output])
}

fn call(name: &str, input: Value) -> (String, Value) {
    (name.into(), input)
}

#[test]
fn claude_calls_tools() {
    let (text, calls, tokens) =
        understood(Provider::Anthropic, include_str!("recorded/claude-call.sse"));
    assert_eq!(text, "");
    assert_eq!(calls, [call("lookup_order", json!({ "order_id": "A-1" }))]);
    assert_eq!(tokens, [3636, 3535, 96]);

    let (text, calls, tokens) =
        understood(Provider::Anthropic, include_str!("recorded/claude-two-calls.sse"));
    assert_eq!(text, "I'll call both tools simultaneously right now!");
    let expected =
        [call("lookup_harbor_label", json!({})), call("lookup_orchard_label", json!({}))];
    assert_eq!(calls, expected);
    assert_eq!(tokens, [700, 0, 70]);
}

#[test]
fn openai_says_something_and_calls_a_tool() {
    let body = include_str!("recorded/openai-words-and-call.sse");
    let (text, calls, tokens) = understood(Provider::OpenAi, body);
    assert_eq!(text, "I’ll quickly check the current weather in Paris now.");
    assert_eq!(calls, [call("get_weather", json!({ "city": "Paris" }))]);
    assert_eq!(tokens, [83, 0, 58]);
}

#[test]
fn an_answer_of_openai_that_was_cut_is_an_error() {
    let whole = read(Provider::OpenAi, include_str!("recorded/openai-cut.sse")).0.unwrap();
    let error = Provider::OpenAi.read_answer(&whole).unwrap_err().to_string();
    assert!(error.contains("longer than max_tokens"), "{error}");
}

/// The server for ChatGPT plans leaves the output out of the last event.
#[test]
fn a_call_is_not_lost_when_the_last_event_has_no_output() {
    let body = include_str!("recorded/openai-end-without-output.sse");
    let (text, calls, tokens) = understood(Provider::OpenAi, body);
    assert_eq!(text, "");
    assert_eq!(calls, [call("ping", json!({}))]);
    assert_eq!(tokens, [56, 0, 14]);
}

#[test]
fn servers_with_the_chat_format_differ_but_all_are_understood() {
    let empty = |name: &str| call(name, json!({}));
    let two = vec![empty("lookup_harbor_label"), empty("lookup_orchard_label")];
    let banana = json!({ "text": "banana", "times": 3 });
    let code = json!({ "code": "beta-code-2286" });
    let calls = [
        (include_str!("recorded/ollama-call.json"), vec![call("repeat_text", banana)], 277),
        (include_str!("recorded/llamacpp-call.sse"), vec![empty("lookup_harbor_label")], 23),
        (include_str!("recorded/openrouter-call.sse"), vec![empty("ping_empty")], 11),
        (include_str!("recorded/deepseek-call.sse"), vec![empty("ping")], 15),
        (include_str!("recorded/groq-thought-and-call.sse"), vec![call("verify_code", code)], 26),
        (include_str!("recorded/venice-two-calls.sse"), two, 16),
    ];
    for (body, expected, output) in calls {
        let (text, calls, tokens) = understood(Provider::OwnServer, body);
        assert_eq!((text.as_str(), calls, tokens[2]), ("", expected, output), "{body}");
    }
    let (text, calls, tokens) =
        understood(Provider::OwnServer, include_str!("recorded/ollama-words.sse"));
    assert!(text.starts_with("{\n  \"city\": \"Tokyo\"") && calls.is_empty(), "{text}");
    assert_eq!(tokens, [526, 0, 42]);
}

/// The one of Gemini was recorded by us, with a made-up key.
#[test]
fn the_reason_of_an_error_is_found_wherever_the_server_puts_it() {
    let errors = [
        ("Claude", r#"{"error":{"message":"no","type":"invalid_request_error"},"type":"error"}"#),
        ("Gemini", r#"[{"error":{"code":400,"message":"no","status":"INVALID_ARGUMENT"}}]"#),
        ("xAI", r#"{"code":"invalid-argument","error":"no"}"#),
        ("Mistral", r#"{"code":"1500","message":"no","object":"error","type":"invalid_model"}"#),
        ("Mistral, wrong key", r#"{"detail":"no"}"#),
        ("Cohere", r#"{"id":"a9a94239","message":"no"}"#),
    ];
    for (server, body) in errors {
        assert_eq!(error_message(body), "no", "{server}");
    }
    assert_eq!(error_message("<h1>Bad gateway</h1>"), "<h1>Bad gateway</h1>");
}
