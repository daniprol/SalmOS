//! The events of the OpenAI chat format, as Gemini, Ollama and other servers send them. They agree on
//! less than one could hope.

use serde_json::{Value, json};

use super::{Listener, Partial, State, append};

pub(super) fn add(partial: &mut Partial, event: &Value, listener: &mut Listener) {
    let answer = &mut partial.answer;
    // The numbers come after the last choice, or with each event. Then the last ones are right.
    for name in ["model", "usage"] {
        if !event[name].is_null() {
            answer[name] = event[name].clone();
        }
    }
    let Some(choice) = event["choices"].get(0) else { return };
    if answer["choices"].is_null() {
        answer["choices"] = json!([{ "message": { "role": "assistant" } }]);
    }
    let delta = &choice["delta"];
    let message = &mut answer["choices"][0]["message"];

    // Ollama says `reasoning`, llama.cpp `reasoning_content`, and some servers send both.
    let thought = [&delta["reasoning"], &delta["reasoning_content"]];
    if let Some(piece) = thought.into_iter().find_map(text) {
        listener.think(piece);
    }
    if let Some(piece) = text(&delta["content"]) {
        append(&mut message["content"], piece);
        listener.say(piece);
    }
    if let Some(piece) = text(&delta["refusal"]) {
        append(&mut message["refusal"], piece);
        listener.begin();
    }
    for piece in delta["tool_calls"].as_array().into_iter().flatten() {
        if !message["tool_calls"].is_array() {
            message["tool_calls"] = json!([]);
        }
        if let Some(calls) = message["tool_calls"].as_array_mut() {
            add_call(calls, piece, listener);
        }
    }
    if choice["finish_reason"].is_string() {
        answer["choices"][0]["finish_reason"] = choice["finish_reason"].clone();
        partial.state = State::Whole;
    }
}

/// Only the first piece of a call has its id and name. Gemini can give several calls the same
/// `index`, so another id is always another call.
fn add_call(calls: &mut Vec<Value>, piece: &Value, listener: &mut Listener) {
    let id = text(&piece["id"]);
    let known = calls.iter().rposition(|call| match id {
        Some(id) => call["id"] == id,
        None => call["index"] == piece["index"],
    });
    let place = known.unwrap_or(calls.len());
    if known.is_none() {
        calls.push(json!({ "index": piece["index"], "id": id.unwrap_or_default() }));
    }
    let call = &mut calls[place];
    let function = &piece["function"];
    if let Some(name) = text(&function["name"]) {
        call["function"]["name"] = name.into();
    }
    // The signature of Gemini.
    if !piece["extra_content"].is_null() {
        call["extra_content"] = piece["extra_content"].clone();
    }
    let input = match &function["arguments"] {
        Value::String(input) => {
            append(&mut call["function"]["arguments"], input);
            input.clone()
        }
        Value::Null => String::new(),
        // Some servers send the finished object.
        whole => {
            call["function"]["arguments"] = whole.clone();
            whole.to_string()
        }
    };
    if known.is_none() || !input.is_empty() {
        listener.call(call["function"]["name"].as_str().unwrap_or_default(), &input);
    }
}

fn text(value: &Value) -> Option<&str> {
    value.as_str().filter(|text| !text.is_empty())
}
