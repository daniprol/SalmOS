//! The events of the Anthropic Messages API.
//! See <https://platform.claude.com/docs/en/build-with-claude/streaming>.

use serde_json::{Value, json};

use super::super::conversation::read_arguments;
use super::{Broken, Listener, Partial, State, append};

/// Events and pieces that are not known here are left out, because Anthropic may add new ones.
pub(super) fn add(
    partial: &mut Partial,
    event: &Value,
    listener: &mut Listener,
) -> Result<(), Broken> {
    let answer = &mut partial.answer;
    match event["type"].as_str() {
        Some("message_start") if event["message"].is_object() => {
            *answer = event["message"].clone();
        }
        Some("content_block_start") => start_block(answer, event, listener)?,
        Some("content_block_delta") => {
            let block = event["index"].as_u64().and_then(|index| {
                answer["content"].as_array_mut()?.get_mut(usize::try_from(index).ok()?)
            });
            add_piece(block.ok_or_else(out_of_order)?, &event["delta"], listener);
        }
        // The numbers count from the start of the answer, so the last ones are right.
        Some("message_delta") => {
            merge(answer, &event["delta"]);
            merge(&mut answer["usage"], &event["usage"]);
        }
        Some("message_stop") => {
            for block in answer["content"].as_array_mut().into_iter().flatten() {
                if block["input"].is_string() {
                    block["input"] = read_arguments(&block["input"]);
                }
            }
            partial.state = State::Over;
        }
        _ => {}
    }
    Ok(())
}

fn start_block(answer: &mut Value, event: &Value, listener: &mut Listener) -> Result<(), Broken> {
    let block = &event["content_block"];
    // Another model goes on after a safety filter. Without a stream, `model` is the last one too.
    if block["type"] == "fallback" && block["to"]["model"].is_string() {
        answer["model"] = block["to"]["model"].clone();
    }
    let blocks = answer["content"].as_array_mut().ok_or_else(out_of_order)?;
    if !block.is_object() || event["index"].as_u64() != Some(blocks.len() as u64) {
        return Err(out_of_order());
    }
    // Two thoughts, or two texts, one after the other are two paragraphs.
    let is_next = |kind: &str| {
        let last = blocks.last().filter(|last| last["type"] == kind);
        last.and_then(|last| last[kind].as_str()).is_some_and(|text| !text.is_empty())
    };
    match block["type"].as_str() {
        Some("thinking") => {
            listener.think(if is_next("thinking") { "\n\n" } else { "" });
            listener.think(block["thinking"].as_str().unwrap_or_default());
        }
        Some("text") => {
            listener.say(if is_next("text") { "\n\n" } else { "" });
            listener.say(block["text"].as_str().unwrap_or_default());
        }
        Some("tool_use") => listener.call(block["name"].as_str().unwrap_or_default(), ""),
        _ => {}
    }
    blocks.push(block.clone());
    Ok(())
}

fn add_piece(block: &mut Value, delta: &Value, listener: &mut Listener) {
    let piece = |name: &str| delta[name].as_str().unwrap_or_default();
    match delta["type"].as_str() {
        Some("text_delta") => {
            append(&mut block["text"], piece("text"));
            listener.say(piece("text"));
        }
        Some("thinking_delta") => {
            append(&mut block["thinking"], piece("thinking"));
            listener.think(piece("thinking"));
        }
        Some("signature_delta") => block["signature"] = delta["signature"].clone(),
        // The input is an empty object until its first piece, and then a text until the end.
        Some("input_json_delta") if !piece("partial_json").is_empty() => {
            append(&mut block["input"], piece("partial_json"));
            listener.call(block["name"].as_str().unwrap_or_default(), piece("partial_json"));
        }
        _ => {}
    }
}

fn merge(into: &mut Value, news: &Value) {
    if !into.is_object() {
        *into = json!({});
    }
    for (name, value) in news.as_object().into_iter().flatten() {
        if !value.is_null() {
            into[name] = value.clone();
        }
    }
}

/// A piece without its place would be lost, and the rest is only half an answer.
fn out_of_order() -> Broken {
    Broken::Server { text: "the pieces came in the wrong order".into(), is_passing: false }
}
