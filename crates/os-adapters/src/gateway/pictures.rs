//! Pictures in the results of tools, such as a photo or a page of a scan. Each provider has its own JSON for them. In front of
//! each one stands its name, because a model can get several at once.

use os_core::PictureForModel;
use serde_json::{Value, json};

use super::provider::Provider;

/// What a model gets instead that can't see.
const NOT_SEEN: &str = "(Here is a picture, but this model can't see pictures. Don't guess what is on it. Tell the \
                        person that they can choose a model that sees in Settings, on the page Agent.)";
/// How servers call it when they refuse a picture: `image input is not supported`, `not a multimodal model`.
const REFUSALS: [&str; 4] = ["image", "vision", "multimodal", "multi-modal"];
/// The types of the blocks with a picture in the three formats.
const TYPES: [&str; 3] = ["image", "input_image", "image_url"];

/// Blocks for the content of a message: the name and then the picture, for each of them.
pub(super) fn blocks<'a>(
    provider: Provider,
    pictures: impl IntoIterator<Item = &'a PictureForModel>,
) -> Vec<Value> {
    pictures.into_iter().flat_map(|it| [text(provider, &it.name), block(provider, it)]).collect()
}

pub(super) fn text(provider: Provider, text: &str) -> Value {
    let kind = if provider == Provider::OpenAi { "input_text" } else { "text" };
    json!({ "type": kind, "text": text })
}

fn block(provider: Provider, picture: &PictureForModel) -> Value {
    let PictureForModel { kind, data, .. } = picture;
    let address = || format!("data:{kind};base64,{data}");
    match provider {
        Provider::Anthropic => json!({
            "type": "image",
            "source": { "type": "base64", "media_type": kind, "data": data }
        }),
        Provider::OpenAi => {
            json!({ "type": "input_image", "image_url": address(), "detail": "high" })
        }
        Provider::Gemini | Provider::OwnServer => {
            json!({ "type": "image_url", "image_url": { "url": address() } })
        }
    }
}

/// Whether a server refused a question because of a picture in it.
pub(super) fn is_refused(problem: &str) -> bool {
    let problem = problem.to_lowercase();
    problem.starts_with("http ") && REFUSALS.iter().any(|word| problem.contains(word))
}

/// Puts words in the place of all pictures in a conversation, and says whether there were any.
pub(super) fn take_out(provider: Provider, messages: &mut [Value]) -> bool {
    let mut had_some = false;
    for message in messages {
        // A tool result is a block with more blocks in it, or an item with an output.
        for place in ["content", "output"] {
            let Some(blocks) = message[place].as_array_mut() else { continue };
            for block in blocks.iter_mut() {
                if block["type"].as_str().is_some_and(|kind| TYPES.contains(&kind)) {
                    *block = text(provider, NOT_SEEN);
                    had_some = true;
                }
            }
            had_some |= take_out(provider, blocks);
        }
    }
    had_some
}
