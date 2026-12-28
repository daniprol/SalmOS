//! The bouncer: a small model decides whether an event deserves attention, and answers with one
//! JSON object.

use os_core::{BouncerDecision, EventRecord, OsError};
use serde_json::{Value, json};

/// Room for the decision and a little thinking. See `GatewayConfig::bouncer_effort` for more of it.
pub(super) const MAX_TOKENS: u32 = 1024;

/// What to send about an event.
pub(super) fn question(event: &EventRecord, state: &Value) -> String {
    json!({ "event": event, "state": state }).to_string()
}

/// The shape that providers enforce, as [`BouncerDecision::read`] wants it. Every field is required, because
/// some of them know no optional fields. `payload` is a text, because they know no objects with free fields
/// either.
pub(super) fn schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "decision": { "type": "string", "enum": ["IGNORE", "SHOW_GHOST_HINT", "WAKE_LLM"] },
            "label": {
                "type": "string",
                "description": "SHOW_GHOST_HINT: the text of the button. Otherwise empty."
            },
            "msg_type": {
                "type": "string",
                "description": "SHOW_GHOST_HINT: the message that the button sends. Otherwise empty."
            },
            "payload": {
                "type": "string",
                "description": "SHOW_GHOST_HINT: a JSON object with the fields of the message, when it \
                                has some. Otherwise empty."
            },
            "prompt": {
                "type": "string",
                "description": "WAKE_LLM, and SHOW_GHOST_HINT with `os.ask`: the task for the large \
                                model. Otherwise empty."
            }
        },
        "required": ["decision", "label", "msg_type", "payload", "prompt"],
        "additionalProperties": false
    })
}

/// Reads the decision. Small local models like to write something around the JSON.
pub(super) fn read_decision(text: &str) -> Result<BouncerDecision, OsError> {
    let json = match (text.find('{'), text.rfind('}')) {
        (Some(start), Some(end)) if start < end => &text[start..=end],
        _ => text,
    };
    BouncerDecision::read(&serde_json::from_str(json)?).map_err(|problem| {
        OsError::Brain(format!("the answer of the small model can't be used: {problem}"))
    })
}
