//! The other page of the history: every message of the event bus, for the curious.

use os_core::{EventRecord, Message, UiNode, tr, tr_with};
use serde_json::Value;

use super::History;
use super::moments::who;
use crate::apps::widgets::{dim, shorten, table};

impl History {
    pub(super) fn events(&self) -> Vec<UiNode> {
        let newest_first = || self.system.events.iter().rev();
        let selected = newest_first().position(|event| Some(event.seq) == self.model.event);
        let details = match selected.and_then(|index| newest_first().nth(index)) {
            Some(event) => shorten(&payload_text(&event.message.payload, 200), 400),
            None => tr("Click a line to see all of it").into(),
        };
        let row = |event: &EventRecord| {
            let Message { actor, window_id, msg_type, payload } = &event.message;
            let details = shorten(&payload_text(payload, 30), 40);
            vec![self.time(event.at_ms), who(actor), window_id.clone(), msg_type.clone(), details]
        };
        let headers = [tr("Time"), tr("Who"), tr("Window"), tr("Message"), tr("Details")];
        let rows = newest_first().map(row).collect();
        let icons = newest_first().map(|event| self.icon_of(&event.message.window_id)).collect();
        vec![table("event", &headers, rows, icons, selected), dim(details)]
    }
}

/// A payload in one line, such as `path: a.txt, content: Dear Ana…`. Long texts are cut first,
/// because a payload can hold a whole file.
fn payload_text(payload: &Value, max_text: usize) -> String {
    match payload {
        Value::Object(fields) => {
            let field = |(name, value)| format!("{name}: {}", payload_text(value, max_text));
            fields.iter().map(field).collect::<Vec<_>>().join(", ")
        }
        Value::Array(items) => tr_with("{count} items", &[("count", &items.len())]),
        Value::String(text) => shorten(&text.replace('\n', " "), max_text),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}
