//! The events of the OpenAI Responses API. The last one has the whole answer, so the pieces before it
//! are only for the person who waits.
//! See <https://developers.openai.com/api/docs/guides/streaming-responses>.

use serde_json::Value;

use super::{Listener, Partial, State};

pub(super) fn add(partial: &mut Partial, event: &Value, listener: &mut Listener) {
    let piece = event["delta"].as_str().unwrap_or_default();
    // Until the end, `answer` has the names of the calls by their place in the output.
    let place = event["output_index"].to_string();
    match event["type"].as_str() {
        Some("response.output_item.added") => {
            listener.begin();
            if let Some(name) = event["item"]["name"].as_str() {
                partial.answer[place] = name.into();
                listener.call(name, "");
            }
        }
        Some("response.function_call_arguments.delta") => {
            listener.call(partial.answer[place].as_str().unwrap_or_default(), piece);
        }
        Some("response.output_text.delta") => listener.say(piece),
        // Summaries have to be asked for. Open models show their thinking itself.
        Some("response.reasoning_summary_text.delta" | "response.reasoning_text.delta") => {
            listener.think(piece);
        }
        Some("response.reasoning_summary_part.added") if event["summary_index"] != 0 => {
            listener.think("\n\n");
        }
        Some("response.completed" | "response.incomplete" | "response.failed") => {
            partial.answer = event["response"].clone();
            partial.state = State::Over;
        }
        _ => {}
    }
}
