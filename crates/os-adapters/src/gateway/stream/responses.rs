//! The events of the OpenAI Responses API. The last one has the whole answer, so the pieces before it
//! are only for the person who waits. Some servers leave the output out of the last one.
//! See <https://developers.openai.com/api/docs/guides/streaming-responses>.

use serde_json::Value;

use super::{Broken, Listener, Partial, State, is_passing};

pub(super) fn add(
    partial: &mut Partial,
    event: &Value,
    listener: &mut Listener,
) -> Result<(), Broken> {
    let piece = event["delta"].as_str().unwrap_or_default();
    // Until the end, `answer` has the names of the calls by their place in the output, and in `done`
    // the items that are complete.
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
        // Azure says like this that too many tokens were used in this minute, also before the first word.
        Some("response.failed") if is_passing(&event["response"]["error"]) => {
            let text = event["response"]["error"]["message"].as_str();
            let text = text.unwrap_or("it gave no reason").into();
            return Err(Broken::Server { text, is_passing: true });
        }
        Some("response.output_item.done") => match &mut partial.answer["done"] {
            Value::Array(items) => items.push(event["item"].clone()),
            none => *none = vec![event["item"].clone()].into(),
        },
        Some("response.completed" | "response.incomplete" | "response.failed") => {
            let done = partial.answer["done"].take();
            partial.answer = event["response"].clone();
            let has_output = partial.answer["output"].as_array().is_some_and(|it| !it.is_empty());
            if partial.answer.is_object() && done.is_array() && !has_output {
                partial.answer["output"] = done;
            }
            partial.state = State::Over;
        }
        _ => {}
    }
    Ok(())
}
