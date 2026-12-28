//! Whole questions with answers that arrive in pieces, over HTTP.

use super::server::{brain, chunked, cut_off, events, serve, serve_bytes, whole};
use super::*;

fn chat(content: &str) -> Value {
    json!({ "choices": [{ "delta": { "content": content } }] })
}

fn chat_end() -> Value {
    json!({ "choices": [{ "delta": {}, "finish_reason": "stop" }],
        "usage": { "prompt_tokens": 9, "completion_tokens": 3 } })
}

fn reply(text: &str) -> Vec<ToolCall> {
    vec![ToolCall::Reply { text: text.into() }]
}

/// What the brain answers, and the words that the person saw before.
fn ask(brain: &mut Gateway) -> (Result<Vec<ToolCall>, OsError>, String) {
    let mut said = String::new();
    let answer = brain.reason(&request(vec![]), &mut |progress| {
        if let Progress::Saying(text) = progress {
            said.push_str(&text);
        }
    });
    (answer, said)
}

fn thinking_and_a_call() -> Vec<Value> {
    vec![
        json!({ "type": "message_start", "message": { "model": "claude-opus-5-6", "content": [],
            "usage": { "input_tokens": 1000, "output_tokens": 1 } } }),
        json!({ "type": "content_block_start", "index": 0,
            "content_block": { "type": "thinking", "thinking": "", "signature": "" } }),
        json!({ "type": "content_block_delta", "index": 0,
            "delta": { "type": "thinking_delta", "thinking": "Überlegen" } }),
        json!({ "type": "content_block_delta", "index": 0,
            "delta": { "type": "signature_delta", "signature": "abc" } }),
        json!({ "type": "content_block_start", "index": 1, "content_block":
            { "type": "tool_use", "id": "t1", "name": "inspect_ui", "input": {} } }),
        json!({ "type": "content_block_delta", "index": 1,
            "delta": { "type": "input_json_delta", "partial_json": "{\"window_id\":\"a\"}" } }),
        json!({ "type": "message_delta", "delta": { "stop_reason": "tool_use" },
            "usage": { "output_tokens": 100 } }),
        json!({ "type": "message_stop" }),
    ]
}

#[test]
fn a_task_goes_on_with_the_thinking_that_came_in_pieces() {
    let done = json!({ "stop_reason": "end_turn", "content": [{ "type": "text", "text": "Ok" }] });
    let first = chunked(&events(&thinking_and_a_call()));
    let (url, server) = serve_bytes(vec![first, whole("200 OK", &done)]);
    let mut brain = brain(Provider::Anthropic, url);
    // The fake server is on this computer, where models are free.
    brain.config.base_url = Provider::Anthropic.base_url().into();

    let calls = brain.reason(&request(vec![]), &mut |_| {}).unwrap();
    assert_eq!(calls, [inspect("a")]);
    let usage = &brain.take_usage()[0];
    assert_eq!((usage.input_tokens, usage.output_tokens, usage.cost_usd), (1000, 100, Some(0.006)));
    assert!(usage.first_token_ms.unwrap() <= usage.latency_ms);

    let history = vec![(inspect("a"), ToolResult::ok("A"))];
    assert_eq!(brain.reason(&request(history), &mut |_| {}), Ok(reply("Ok")));
    assert_eq!(brain.take_usage()[0].first_token_ms, None, "it came in one piece");

    let seen = server.join().unwrap();
    assert_eq!(seen[0].body["stream"], true);
    assert_eq!(seen[0].body["thinking"]["display"], "summarized");
    assert_eq!(seen[0].body["tools"][0]["eager_input_streaming"], true);
    let thinking = json!({ "type": "thinking", "thinking": "Überlegen", "signature": "abc" });
    assert_eq!(seen[1].body["messages"][1]["content"][0], thinking);
    assert_eq!(seen[1].body["messages"][2]["content"][0]["tool_use_id"], "t1");
}

#[test]
fn openai_and_chat_servers_are_asked_for_a_stream_that_they_know() {
    let answer = json!({ "status": "completed", "output": [
        { "type": "message", "content": [{ "type": "output_text", "text": "Hi" }] }
    ] });
    let openai = events(&[
        json!({ "type": "response.output_text.delta", "delta": "Hi" }),
        json!({ "type": "response.completed", "response": answer }),
    ]);
    let chat = events(&[chat("H"), chat("i"), chat_end()]) + "data: [DONE]\n\n";
    for (provider, stream, options) in [
        (Provider::OpenAi, &openai, Value::Null),
        (Provider::OwnServer, &chat, json!({ "include_usage": true })),
    ] {
        let (url, server) = serve_bytes(vec![chunked(stream)]);
        assert_eq!(ask(&mut brain(provider, url)), (Ok(reply("Hi")), "Hi".into()));
        let body = &server.join().unwrap()[0].body;
        assert_eq!((&body["stream"], &body["stream_options"]), (&json!(true), &options));
        assert!(body["reasoning"]["summary"].is_null(), "not every account may ask for it");
    }
}

#[test]
fn a_server_that_rejects_streams_is_asked_without_one_and_not_again() {
    let problem = json!({ "detail": [{ "loc": ["body", "stream_options"], "msg": "forbidden" }] });
    let answer =
        json!({ "choices": [{ "finish_reason": "stop", "message": { "content": "Hi" } }] });
    let (url, server) = serve(vec![
        ("422 Unprocessable Entity", problem),
        ("200 OK", answer.clone()),
        ("200 OK", answer),
    ]);
    let mut brain = brain(Provider::OwnServer, url);
    assert_eq!(ask(&mut brain).0, Ok(reply("Hi")));
    assert_eq!(ask(&mut brain).0, Ok(reply("Hi")));
    let streams: Vec<_> =
        server.join().unwrap().iter().map(|seen| seen.body["stream"].clone()).collect();
    assert_eq!(streams, [json!(true), Value::Null, Value::Null]);
}

#[test]
fn an_error_in_the_middle_is_not_repeated_and_hides_the_key() {
    let error = json!({ "error": { "message": "out of memory, sk-secret", "code": 500 } });
    let (url, server) = serve_bytes(vec![chunked(&events(&[chat("Hel"), error]))]);
    let mut brain = brain(Provider::Gemini, url);
    brain.config.base_url = Provider::Gemini.base_url().into();
    let (answer, said) = ask(&mut brain);
    let text = "the server stopped the answer: out of memory, (hidden)";
    assert_eq!((answer, said.as_str()), (Err(OsError::Brain(text.into())), "Hel"));
    let usage = &brain.take_usage()[0];
    assert_eq!((usage.status, usage.cost_usd), (CallStatus::Error, None), "it may cost something");
    assert!(usage.first_token_ms.is_some());
    assert_eq!(server.join().unwrap().len(), 1);
}

#[test]
fn a_connection_that_breaks_in_the_middle_is_an_error() {
    let (url, server) = serve_bytes(vec![cut_off(&events(&[chat("Hel")]))]);
    let mut brain = brain(Provider::OwnServer, url);
    let (answer, said) = ask(&mut brain);
    assert!(answer.unwrap_err().to_string().contains("was cut off"));
    assert_eq!((said.as_str(), brain.take_usage()[0].cost_usd), ("Hel", None));
    assert_eq!(server.join().unwrap().len(), 1);
}

#[test]
fn before_the_first_piece_it_tries_again() {
    let start = thinking_and_a_call()[0].clone();
    let busy = json!({ "type": "error",
        "error": { "type": "overloaded_error", "message": "Overloaded" } });
    let (url, server) = serve_bytes(vec![
        chunked(&events(&[start.clone(), busy])),
        cut_off(&events(&[start])),
        chunked(&events(&thinking_and_a_call())),
    ]);
    assert_eq!(ask(&mut brain(Provider::Anthropic, url)).0, Ok(vec![inspect("a")]));
    assert_eq!(server.join().unwrap().len(), 3);

    // Azure begins an answer before it counts the tokens of this minute.
    let begun = json!({ "type": "response.created", "response": { "status": "in_progress" } });
    let busy = json!({ "type": "response.failed", "response": { "status": "failed",
        "error": { "code": "rate_limit_exceeded", "message": "Too many tokens" } } });
    let done = json!({ "type": "response.completed", "response": { "status": "completed",
        "output": [{ "type": "message", "content": [{ "type": "output_text", "text": "Ok" }] }] } });
    let (url, server) =
        serve_bytes(vec![chunked(&events(&[begun, busy])), chunked(&events(&[done]))]);
    assert_eq!(ask(&mut brain(Provider::OpenAi, url)).0, Ok(reply("Ok")));
    assert_eq!(server.join().unwrap().len(), 2);

    let wrong = json!({ "type": "error",
        "error": { "type": "invalid_request_error", "message": "too long" } });
    let (url, server) = serve_bytes(vec![chunked(&events(&[wrong]))]);
    assert!(ask(&mut brain(Provider::Anthropic, url)).0.is_err());
    assert_eq!(server.join().unwrap().len(), 1);
}

#[test]
fn the_bouncer_gets_its_answer_in_one_piece() {
    let (url, server) = serve(vec![("200 OK", json!({}))]);
    brain(Provider::OwnServer, url).classify_event(&event(), &json!({})).unwrap_err();
    assert!(server.join().unwrap()[0].body["stream"].is_null());
}

#[test]
fn another_gateway_answers_while_the_first_one_waits_for_results() {
    let calls = chunked(&events(&thinking_and_a_call()));
    let (url, server) = serve_bytes(vec![calls.clone(), calls]);
    let mut first = brain(Provider::Anthropic, url);
    first.reason(&request(vec![]), &mut |_| {}).unwrap();
    let mut second = first.another().unwrap();
    assert_eq!(second.name(), "large");
    second.reason(&request(vec![]), &mut |_| {}).unwrap();
    assert_eq!((first.take_usage().len(), second.take_usage().len()), (1, 1));
    assert!(first.conversation.is_some());
    let seen = server.join().unwrap();
    assert_eq!(seen[1].body["messages"].as_array().unwrap().len(), 1, "it starts from nothing");
}
