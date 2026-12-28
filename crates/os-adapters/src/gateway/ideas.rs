//! The question for ideas: one short question to a model, and an answer that is one JSON object. The person
//! waits for the ideas for a window, so the large model has them, and thinks little. A small model is enough
//! for a letter.

use os_core::{Idea, IdeasAbout, OsError, Tier};
use serde_json::{Value, json};

use super::GatewayConfig;

/// Room for the step for a letter, and a little thinking. Whoever wants more of that needs more room.
const LETTER_ROOM: u32 = 1024;

/// What to ask, and whom.
pub(super) struct Question<'a> {
    pub model: &'a str,
    pub effort: Option<&'a str>,
    /// How long the answer may be. The thinking counts too.
    pub room: u32,
    pub text: String,
}

impl<'a> Question<'a> {
    pub fn new(config: &'a GatewayConfig, about: IdeasAbout, state: &Value) -> Self {
        let text = json!({ "about": about, "state": state }).to_string();
        let usual = config.provider.usual_effort(Tier::Bouncer);
        match about {
            IdeasAbout::Window => {
                // Less than usual only when somebody chose that.
                let chosen = Some(config.architect_effort.as_str());
                let effort = chosen.filter(|it| ["none", "minimal"].contains(it)).or(usual);
                Question { model: &config.architect_model, effort, room: config.max_tokens, text }
            }
            IdeasAbout::Letter => {
                let chosen = config.bouncer_effort.as_str();
                let room = match chosen {
                    "" | "none" | "minimal" | "low" => LETTER_ROOM,
                    _ => config.max_tokens,
                };
                let effort = Some(chosen).filter(|it| !it.is_empty()).or(usual);
                Question { model: &config.bouncer_model, effort, room, text }
            }
        }
    }
}

/// The shape that providers enforce, as [`Idea::read_all`] wants it. Every field is required, because some of
/// them know no optional fields. `payload` is a text, because they know no objects with free fields either.
pub(super) fn schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "ideas": { "type": "array", "items": {
                "type": "object",
                "properties": {
                    "label": { "type": "string", "description": "What the person reads." },
                    "msg_type": {
                        "type": "string",
                        "description": "`os.ask`, or one of the `messages`."
                    },
                    "payload": {
                        "type": "string",
                        "description": "A JSON object with the fields of the message, when it has \
                                        some. Otherwise empty."
                    },
                    "prompt": {
                        "type": "string",
                        "description": "With `os.ask`: the request to the agent. Otherwise empty."
                    }
                },
                "required": ["label", "msg_type", "payload", "prompt"],
                "additionalProperties": false
            } }
        },
        "required": ["ideas"],
        "additionalProperties": false
    })
}

/// Reads the ideas. Small local models like to write something around the JSON.
pub(super) fn read(text: &str) -> Result<Vec<Idea>, OsError> {
    let json = match (text.find('{'), text.rfind('}')) {
        (Some(start), Some(end)) if start < end => &text[start..=end],
        _ => text,
    };
    let answer = serde_json::from_str(json).map_err(|error| error.to_string());
    answer.and_then(|answer: Value| Idea::read_all(&answer)).map_err(|problem| {
        OsError::Brain(format!("the answer of the model can't be used: {problem}"))
    })
}
