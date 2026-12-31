//! The questions without tools: one question to a model, and an answer that is one JSON object of a form that the
//! provider enforces. The person waits for most of them, so the large model answers, and thinks little. A small model
//! is enough for a letter.

use os_core::{Form, OsError, PictureForModel, Quick, QuickAnswer, Tier};
use serde_json::{Value, json};

use super::provider::Provider;
use super::{GatewayConfig, pictures};

/// Room for the step for a letter, and a little thinking. Whoever wants more of that needs more room.
const LETTER_ROOM: u32 = 1024;

/// What to ask, and whom.
pub(super) struct Question<'a> {
    pub about: Quick,
    pub form: Form,
    pub model: &'a str,
    pub effort: Option<&'a str>,
    /// How long the answer may be. The thinking counts too.
    pub room: u32,
    text: String,
    pictures: &'a [PictureForModel],
}

impl<'a> Question<'a> {
    pub fn new(
        config: &'a GatewayConfig,
        about: Quick,
        state: &Value,
        pictures: &'a [PictureForModel],
    ) -> Self {
        let text = json!({ "about": about, "state": state }).to_string();
        let form = about.form();
        let usual = config.provider.usual_effort(Tier::Bouncer);
        match about {
            Quick::Window | Quick::GoOn | Quick::Entries | Quick::Fill => {
                // Less than usual only when somebody chose that.
                let chosen = Some(config.architect_effort.as_str());
                let effort = chosen.filter(|it| ["none", "minimal"].contains(it)).or(usual);
                let (model, room) = (&config.architect_model, config.max_tokens);
                Question { about, form, model, effort, room, text, pictures }
            }
            Quick::Letter => {
                let chosen = config.bouncer_effort.as_str();
                let room = match chosen {
                    "" | "none" | "minimal" | "low" => LETTER_ROOM,
                    _ => config.max_tokens,
                };
                let effort = Some(chosen).filter(|it| !it.is_empty()).or(usual);
                Question { about, form, model: &config.bouncer_model, effort, room, text, pictures }
            }
        }
    }

    /// The content of the one message: a text, or blocks when there are pictures.
    pub fn content(&self, provider: Provider) -> Value {
        if self.pictures.is_empty() {
            return json!(self.text);
        }
        let mut blocks = vec![pictures::text(provider, &self.text)];
        blocks.extend(pictures::blocks(provider, self.pictures));
        json!(blocks)
    }
}

/// The shape that providers enforce, as [`Quick::read`] wants it. Every field is required, because some of them know no
/// optional fields. `payload` is a text, because they know no objects with free fields either.
pub(super) fn schema(form: Form) -> Value {
    match form {
        Form::Ideas => object(json!({ "ideas": list(object(json!({
            "label": text("What the person reads."),
            "msg_type": text("`os.ask`, or one of the `messages`."),
            "payload": text(PAYLOAD),
            "prompt": text("With `os.ask`: the request to the agent. Otherwise empty."),
        }))) })),
        Form::Changes => object(json!({
            "cant": text("Why changes are not enough here. Otherwise empty."),
            "lines": list(object(json!({
                "line": { "type": "integer", "description": "Its number, or 0 for new lines at the end." },
                "old": text("The text of this line, exactly. Empty at the end."),
                "new": list(text("A line in its place.")),
                "unsure": text(UNSURE),
            }))),
            "entries": list(object(json!({
                "msg_type": text("One of the `messages`."),
                "payload": text(PAYLOAD),
                "unsure": text(UNSURE),
            }))),
            "note": text(NOTE),
        })),
        Form::Cells => object(json!({
            "cant": text("Why this can't be done from the table. Otherwise empty."),
            "cells": list(object(json!({
                "row": { "type": "integer", "description": "The number of the row." },
                "text": list(text("The new cell, one for each of the `columns`.")),
                "unsure": text(UNSURE),
            }))),
            "note": text(NOTE),
        })),
    }
}

const PAYLOAD: &str =
    "A JSON object with the fields of the message, when it has some. Otherwise empty.";
const UNSURE: &str =
    "Why the person should check this one, in a few words. Empty when it is clear.";

const NOTE: &str = "One short sentence for the person, or empty.";

fn text(about: &str) -> Value {
    json!({ "type": "string", "description": about })
}

fn list(items: Value) -> Value {
    json!({ "type": "array", "items": items })
}

fn object(fields: Value) -> Value {
    let names: Vec<&String> = fields.as_object().into_iter().flat_map(|it| it.keys()).collect();
    json!({
        "type": "object", "required": names, "properties": fields, "additionalProperties": false
    })
}

/// Reads the answer. Small local models like to write something around the JSON.
pub(super) fn read(about: Quick, text: &str) -> Result<QuickAnswer, OsError> {
    let json = match (text.find('{'), text.rfind('}')) {
        (Some(start), Some(end)) if start < end => &text[start..=end],
        _ => text,
    };
    let answer = serde_json::from_str(json).map_err(|error| error.to_string());
    answer.and_then(|answer: Value| about.read(&answer)).map_err(|problem| {
        OsError::Brain(format!("the answer of the model can't be used: {problem}"))
    })
}
