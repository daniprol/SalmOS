//! Answers in pieces, put together without a network. The pieces end in the middle of everything.

use std::io::BufReader;

use super::server::events;
use super::*;
use crate::gateway::stream::{Broken, collect};

fn thinking(text: &str) -> Progress {
    Progress::Thinking(text.into())
}

fn saying(text: &str) -> Progress {
    Progress::Saying(text.into())
}

fn calling(tool: &str, input: &str) -> Progress {
    Progress::Calling { tool: tool.into(), input: input.into() }
}

/// The answer, and what the person saw. The reader gives three bytes at a time.
pub(super) fn read(provider: Provider, text: &str) -> (Result<Value, Broken>, Vec<Progress>) {
    let mut told = Vec::new();
    let mut tell = |progress| told.push(progress);
    let reader = BufReader::with_capacity(3, text.as_bytes());
    let answer = collect(provider, reader, &mut Listener::new(&mut tell));
    (answer, told)
}

fn block(index: u32, block: Value) -> Value {
    json!({ "type": "content_block_start", "index": index, "content_block": block })
}

fn piece(index: u32, delta: Value) -> Value {
    json!({ "type": "content_block_delta", "index": index, "delta": delta })
}

fn input(index: u32, json: &str) -> Value {
    piece(index, json!({ "type": "input_json_delta", "partial_json": json }))
}

fn anthropic(blocks: Vec<Value>, end: Value) -> String {
    let start = json!({ "type": "message_start", "message": {
        "model": "claude-opus-5-6", "role": "assistant", "content": [], "stop_reason": null,
        "usage": { "input_tokens": 100, "cache_read_input_tokens": 70, "output_tokens": 1 }
    } });
    let mut all = vec![start, json!({ "type": "ping" })];
    all.extend(blocks);
    all.extend([end, json!({ "type": "message_stop" })]);
    events(&all)
}

fn stop(reason: &str) -> Value {
    json!({ "type": "message_delta", "delta": { "stop_reason": reason },
        "usage": { "output_tokens": 42 } })
}

#[test]
fn anthropic_pieces_become_the_blocks_of_an_answer_in_one_piece() {
    let text = anthropic(
        vec![
            block(0, json!({ "type": "thinking", "thinking": "", "signature": "" })),
            piece(0, json!({ "type": "thinking_delta", "thinking": "" })),
            piece(0, json!({ "type": "thinking_delta", "thinking": "Größe " })),
            piece(0, json!({ "type": "thinking_delta", "thinking": "prüfen 🐟" })),
            piece(0, json!({ "type": "signature_delta", "signature": "abc" })),
            json!({ "type": "content_block_stop", "index": 0 }),
            block(1, json!({ "type": "thinking", "thinking": "", "signature": "" })),
            piece(1, json!({ "type": "thinking_delta", "thinking": "Now look." })),
            piece(1, json!({ "type": "signature_delta", "signature": "def" })),
            block(2, json!({ "type": "tool_use", "id": "t1", "name": "inspect_ui", "input": {} })),
            input(2, ""),
            input(2, "{\"window_"),
            input(2, "id\":\"a\"}"),
            block(3, json!({ "type": "tool_use", "id": "t2", "name": "inspect_ui", "input": {} })),
            json!({ "type": "something_new", "index": 9 }),
        ],
        stop("tool_use"),
    );
    let (answer, told) = read(Provider::Anthropic, &text);
    let answer = answer.unwrap();
    assert_eq!(
        answer["content"],
        json!([
            { "type": "thinking", "thinking": "Größe prüfen 🐟", "signature": "abc" },
            { "type": "thinking", "thinking": "Now look.", "signature": "def" },
            { "type": "tool_use", "id": "t1", "name": "inspect_ui", "input": { "window_id": "a" } },
            { "type": "tool_use", "id": "t2", "name": "inspect_ui", "input": {} }
        ])
    );
    assert_eq!(answer["stop_reason"], "tool_use");
    let tokens = &Provider::Anthropic.read_tokens(&answer, "large")[0];
    assert_eq!((tokens.input, tokens.cached, tokens.output), (170, 70, 42));
    assert_eq!(
        told,
        [
            thinking("Größe "),
            thinking("prüfen 🐟"),
            thinking("\n\n"),
            thinking("Now look."),
            calling("inspect_ui", ""),
            calling("inspect_ui", "{\"window_"),
            calling("inspect_ui", "id\":\"a\"}"),
            calling("inspect_ui", ""),
        ]
    );
}

#[test]
fn a_model_that_was_stopped_in_the_middle_leaves_only_its_text() {
    let end = json!({ "type": "message_delta", "delta": { "stop_reason": "end_turn" }, "usage": {
        "output_tokens": 7, "iterations": [
            { "type": "message", "input_tokens": 100, "output_tokens": 5 },
            { "type": "fallback_message", "input_tokens": 100, "output_tokens": 7 }
        ]
    } });
    let switch = json!({ "type": "fallback", "from": { "model": "claude-opus-5-6" },
        "to": { "model": "claude-opus-4-8" } });
    let text = anthropic(
        vec![
            block(0, json!({ "type": "thinking", "thinking": "Hm", "signature": "abc" })),
            block(1, json!({ "type": "text", "text": "One, " })),
            block(2, json!({ "type": "tool_use", "id": "t1", "name": "run_command", "input": {} })),
            block(3, switch.clone()),
            block(4, json!({ "type": "text", "text": "two." })),
        ],
        end,
    );
    let answer = read(Provider::Anthropic, &text).0.unwrap();
    let models = Provider::Anthropic.read_tokens(&answer, "claude-opus-5-6");
    let models: Vec<_> = models.iter().map(|it| (it.model.as_str(), it.output)).collect();
    assert_eq!(models, [("claude-opus-5-6", 5), ("claude-opus-4-8", 7)]);

    let answer = Provider::Anthropic.read_answer(&answer).unwrap();
    assert_eq!((answer.text.as_str(), answer.calls.len()), ("One, two.", 0));
    let texts = |text: &str| json!({ "type": "text", "text": text });
    assert_eq!(answer.messages[0]["content"], json!([texts("One, "), switch, texts("two.")]));
}

#[test]
fn a_refusal_in_the_middle_keeps_its_reason() {
    let end = json!({ "type": "message_delta",
        "delta": { "stop_reason": "refusal", "stop_details": { "category": "cyber" } } });
    let text = anthropic(vec![block(0, json!({ "type": "text", "text": "Well" }))], end);
    let answer = read(Provider::Anthropic, &text).0.unwrap();
    let error = Provider::Anthropic.read_answer(&answer).unwrap_err().to_string();
    assert!(error.contains("declined this request (cyber)"), "{error}");
}

#[test]
fn an_input_that_is_no_json_goes_back_as_something_that_is() {
    let call = json!({ "type": "tool_use", "id": "t1", "name": "inspect_ui", "input": {} });
    let text = anthropic(vec![block(0, call), input(0, "{oops")], stop("tool_use"));
    let answer = read(Provider::Anthropic, &text).0.unwrap();
    let answer = Provider::Anthropic.read_answer(&answer).unwrap();
    assert!(answer.calls[0].to_tool_call().is_err());
    let input = &answer.messages[0]["content"][0]["input"];
    assert_eq!(*input, json!({ "INVALID_JSON": "{oops" }));
}

#[test]
fn openai_tells_the_pieces_and_ends_with_the_whole_answer() {
    let whole = json!({ "status": "completed", "model": "gpt-6.2-sol", "output": [
        { "type": "function_call", "call_id": "c1", "name": "inspect_ui", "arguments": "{}" }
    ] });
    let item = |place: u32, item: Value| json!({ "type": "response.output_item.added", "output_index": place, "item": item });
    let part = |kind: &str, place: u32, delta: &str| json!({ "type": format!("response.{kind}.delta"), "output_index": place, "delta": delta });
    let text = events(&[
        json!({ "type": "response.created", "response": { "status": "in_progress" } }),
        item(0, json!({ "type": "reasoning" })),
        json!({ "type": "response.reasoning_summary_part.added", "summary_index": 0 }),
        part("reasoning_summary_text", 0, "Hm"),
        json!({ "type": "response.reasoning_summary_part.added", "summary_index": 1 }),
        part("reasoning_summary_text", 0, "Yes"),
        item(1, json!({ "type": "message" })),
        part("output_text", 1, "Ich schaue für dich."),
        item(2, json!({ "type": "function_call", "name": "inspect_ui" })),
        part("function_call_arguments", 2, "{}"),
        json!({ "type": "response.completed", "response": whole }),
    ]);
    let (answer, told) = read(Provider::OpenAi, &text);
    assert_eq!(answer.unwrap(), whole);
    let expected = [
        thinking("Hm"),
        thinking("\n\n"),
        thinking("Yes"),
        saying("Ich schaue für dich."),
        calling("inspect_ui", ""),
        calling("inspect_ui", "{}"),
    ];
    assert_eq!(told, expected);
}

fn delta(delta: Value) -> Value {
    json!({ "model": "m", "choices": [{ "index": 0, "delta": delta, "finish_reason": null }] })
}

fn finish(reason: &str) -> Value {
    json!({ "choices": [{ "index": 0, "delta": {}, "finish_reason": reason }] })
}

#[test]
fn the_chat_format_collects_calls_by_index_and_takes_the_last_numbers() {
    let call = |call: Value| delta(json!({ "tool_calls": [call] }));
    let mut text = events(&[
        delta(json!({ "role": "assistant", "content": "" })),
        delta(json!({ "reasoning": "Hm", "reasoning_content": "Hm" })),
        delta(json!({ "content": "Schön" })),
        call(
            json!({ "index": 0, "id": "c1", "function": { "name": "inspect_ui", "arguments": "" } }),
        ),
        call(
            json!({ "index": 1, "id": "c2", "function": { "name": "run_command", "arguments": "{" } }),
        ),
        call(json!({ "index": 0, "function": { "arguments": "{\"window_id\":" } })),
        call(json!({ "index": 1, "function": { "arguments": "\"command\":\"ls\"}" } })),
        call(json!({ "index": 0, "function": { "arguments": "\"a\"}" } })),
        finish("tool_calls"),
        json!({ "choices": [], "usage": { "prompt_tokens": 9, "completion_tokens": 3 } }),
    ]);
    text.push_str("data: [DONE]\n\n");
    let (answer, told) = read(Provider::OwnServer, &text);
    let answer = answer.unwrap();
    let tokens = &Provider::OwnServer.read_tokens(&answer, "x")[0];
    assert_eq!((tokens.model.as_str(), tokens.input, tokens.output), ("m", 9, 3));
    let answer = Provider::OwnServer.read_answer(&answer).unwrap();
    let calls: Vec<_> = answer.calls.iter().map(|call| call.to_tool_call().unwrap()).collect();
    assert_eq!(
        calls,
        [inspect("a"), ToolCall::RunCommand { command: "ls".into(), network: false }]
    );
    assert_eq!(answer.text, "Schön");
    assert_eq!(told[..3], [thinking("Hm"), saying("Schön"), calling("inspect_ui", "")]);
    assert_eq!(told[6], calling("inspect_ui", "\"a\"}"));
}

#[test]
fn gemini_calls_with_the_same_index_stay_apart_and_keep_their_signatures() {
    let extra = json!({ "google": { "thought_signature": "abc" } });
    let call = |id: &str, extra: &Value| {
        delta(json!({ "tool_calls": [{ "index": 0, "id": id, "extra_content": extra,
            "function": { "name": "inspect_ui", "arguments": "{}" } }] }))
    };
    // Without `[DONE]` the reason for the end is enough.
    let text = events(&[call("c1", &extra), call("c2", &Value::Null), finish("stop")]);
    let answer = read(Provider::Gemini, &text).0.unwrap();
    let answer = Provider::Gemini.read_answer(&answer).unwrap();
    let calls = &answer.messages[0]["tool_calls"];
    assert_eq!(calls[0]["extra_content"], extra);
    assert_eq!((&calls[1]["id"], &calls[1]["extra_content"]), (&json!("c2"), &Value::Null));
}

#[test]
fn half_an_answer_is_never_an_answer() {
    let half = events(&[delta(json!({ "content": "Hel" }))]);
    for text in ["", half.as_str(), &format!("{half}data: [DONE]\n\n")] {
        let answer = read(Provider::OwnServer, text).0;
        assert!(matches!(answer, Err(Broken::NoEnd)), "{text}: {answer:?}");
    }
    let text =
        anthropic(vec![block(0, json!({ "type": "text", "text": "Hel" }))], stop("end_turn"));
    let without_stop = text.split("event: message_stop").next().unwrap();
    assert!(matches!(read(Provider::Anthropic, without_stop).0, Err(Broken::NoEnd)));
    let lost = anthropic(vec![block(1, json!({ "type": "text", "text": "x" }))], stop("end_turn"));
    assert!(matches!(read(Provider::Anthropic, &lost).0, Err(Broken::Server { .. })));
    assert!(matches!(read(Provider::Gemini, "data: {\"cho\n\n").0, Err(Broken::NotJson(_))));
}

#[test]
fn strange_events_are_errors_and_not_the_end_of_the_program() {
    let strange = [
        json!(1),
        json!([]),
        json!({ "choices": 1, "usage": 1, "output_index": {} }),
        json!({ "choices": [1] }),
        json!({ "choices": [{ "delta": { "tool_calls": [1, { "function": 1 }] } }] }),
        json!({ "type": "message_delta", "delta": 1, "usage": { "a": 1 } }),
        json!({ "type": "message_start", "message": 1 }),
        json!({ "type": "message_start", "message": { "content": [], "usage": 1 } }),
        json!({ "type": "content_block_start", "index": 0, "content_block": 1 }),
        json!({ "type": "content_block_delta", "index": 0, "delta": 1 }),
        json!({ "type": "message_stop" }),
    ];
    for provider in Provider::ALL {
        for event in &strange {
            let answer = read(provider, &events(&[strange[5].clone(), event.clone()])).0;
            assert!(
                answer.and_then(|it| provider.read_answer(&it).map_err(|_| Broken::NoEnd)).is_err()
            );
        }
    }
}
