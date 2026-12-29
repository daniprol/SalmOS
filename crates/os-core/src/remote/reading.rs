//! Reads a desktop that a newer SalmOS may have sent. Only what this one doesn't know is missing, and a sentence is in
//! its place. The rest works as always.
//!
//! - An unknown widget becomes a sentence, or a column if it has others in it that this SalmOS knows.
//! - An unknown icon becomes a question mark, and another unknown word, such as a style, the usual one.
//! - A question keeps its answers only if this SalmOS understands every field of it. A yes to half of a question would
//!   be a yes to something that nobody has seen.
//!
//! Apps, patches and stored windows are still read strictly: there, an unknown word is a mistake.

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::error::OsError;
use crate::language::tr;
use crate::run::Run;
use crate::ui::{AgentStatus, Desktop, IconName, TextStyle, UiNode};

/// The fields of a widget that hold other widgets.
const INNER: [&str; 3] = ["children", "left", "right"];

/// A desktop as far as this SalmOS can read it.
#[derive(Debug, Default)]
pub(super) struct Reading {
    pub desktop: Desktop,
    /// Whether something is missing.
    pub is_partial: bool,
    /// The ids of the windows where something is missing.
    pub partial_windows: Vec<String>,
}

pub(super) fn read(state: &Value) -> Result<Reading, OsError> {
    let mut questions = state["questions"].as_array().into_iter().flatten();
    if questions.all(is_understood)
        && let Ok(desktop) = Desktop::deserialize(state)
    {
        return Ok(Reading { desktop, ..Reading::default() });
    }
    let mut state = state.clone();
    name_icons(&mut state);
    let mut partial_windows = Vec::new();
    for raw in list(&mut state, "windows") {
        if UiNode::deserialize(&*raw).is_err() {
            partial_windows.push(word(raw, "id"));
            window(raw);
        }
    }
    list(&mut state, "icons").for_each(widget);
    list(&mut state, "questions").for_each(question);
    if state["bar"].is_object() {
        widget(&mut state["bar"]);
    }
    if state["agent"].is_object() {
        list(&mut state["agent"], "runs").for_each(keep_readable::<Run>);
        keep_readable::<AgentStatus>(&mut state["agent"]);
    }
    keep_readable::<Desktop>(&mut state);
    let desktop = Desktop::deserialize(&state).map_err(|_| OsError::OtherVersion)?;
    Ok(Reading { desktop, is_partial: true, partial_windows })
}

fn list<'v>(value: &'v mut Value, key: &str) -> impl Iterator<Item = &'v mut Value> {
    value.get_mut(key).and_then(Value::as_array_mut).into_iter().flatten()
}

fn word(value: &Value, key: &str) -> String {
    value[key].as_str().unwrap_or_default().into()
}

fn reads(widget: &Value) -> bool {
    UiNode::deserialize(widget).is_ok()
}

/// Makes a widget readable, from the inside to the outside.
fn widget(raw: &mut Value) {
    let mut inner = Vec::new();
    for key in INNER {
        let Some(value) = raw.get_mut(key) else { continue };
        // Something that is always readable keeps the place, so that only this widget itself is checked.
        let empty = if value.is_array() { json!([]) } else { json!({ "type": "separator" }) };
        let mut taken = std::mem::replace(value, empty);
        match &mut taken {
            Value::Array(children) => children.iter_mut().for_each(widget),
            child => widget(child),
        }
        inner.push((key, taken));
    }
    if !reads(raw) {
        drop_unknown_words(raw);
    }
    if reads(raw) {
        inner.into_iter().for_each(|(key, value)| raw[key] = value);
        return;
    }
    let children: Vec<Value> = inner
        .into_iter()
        .flat_map(|(_, value)| match value {
            Value::Array(children) => children,
            child => vec![child],
        })
        .collect();
    *raw = if children.is_empty() {
        let notice = UiNode::text(tr("This part needs a newer SalmOS"), TextStyle::Dim);
        json!(notice)
    } else {
        json!({ "type": "column", "children": children })
    };
}

/// A window stays one, whatever is in it, so that the person can move and close it.
fn window(raw: &mut Value) {
    let (id, title) = (word(raw, "id"), word(raw, "title"));
    let place = ["x", "y", "w", "h"].map(|key| raw[key].as_i64().unwrap_or_default() as i32);
    widget(raw);
    if raw["type"] != "window" {
        let [x, y, w, h] = place;
        let children = [raw.take()];
        *raw = json!({ "type": "window", "id": id, "title": title, "x": x, "y": y, "w": w, "h": h,
            "children": children });
    }
}

/// Leaves out what has a usual value and says something that nobody knows here. Lists stay as they are, because the
/// widget sends back positions in them.
fn drop_unknown_words(raw: &mut Value) {
    let Some(fields) = raw.as_object_mut() else { return };
    let kind = fields.get("type").cloned().unwrap_or_default();
    let is_unknown = |key: &str, value: &Value| {
        let probe = json!({ "type": kind, key: value });
        // Alone, a good field only fails because the others are missing.
        let error = UiNode::deserialize(&probe).err().map(|error| error.to_string());
        error.is_some_and(|error| !error.starts_with("missing field"))
    };
    if let Some(Value::Array(menus)) = fields.get_mut("menus") {
        menus.retain(|menu| !is_unknown("menus", &json!([menu])));
    }
    fields.retain(|key, value| {
        let can_go = key != "type" && (key == "tones" || !(value.is_array() || value.is_object()));
        !can_go || !is_unknown(key, value)
    });
}

/// Icons are in many places, and each needs one.
fn name_icons(value: &mut Value) {
    let is_icon = value["type"] == "icon";
    match value {
        Value::Array(items) => items.iter_mut().for_each(name_icons),
        Value::Object(fields) => {
            for (key, value) in fields {
                match value {
                    Value::Array(icons) if key == "icons" => icons.iter_mut().for_each(name_icon),
                    value if key == "icon" || (is_icon && key == "name") => name_icon(value),
                    value => name_icons(value),
                }
            }
        }
        _ => {}
    }
}

fn name_icon(value: &mut Value) {
    if value.is_string() && IconName::deserialize(&*value).is_err() {
        *value = json!(IconName::Question);
    } else {
        name_icons(value);
    }
}

/// Whether this SalmOS knows all that a question says, so that the person can answer it. Without its id, nobody can
/// answer it here anyway.
fn is_understood(raw: &Value) -> bool {
    match UiNode::deserialize(raw) {
        Ok(UiNode::Permission { id, .. }) if id.is_empty() => true,
        Ok(known @ UiNode::Permission { .. }) => has_all(&json!(known), raw),
        _ => false,
    }
}

/// Whether nothing of `raw` got lost in `known`.
fn has_all(known: &Value, raw: &Value) -> bool {
    match (known, raw) {
        (Value::Object(known), Value::Object(raw)) => {
            raw.iter().all(|(key, value)| known.get(key).is_some_and(|known| has_all(known, value)))
        }
        (Value::Array(known), Value::Array(raw)) => {
            known.len() == raw.len()
                && known.iter().zip(raw).all(|(known, value)| has_all(known, value))
        }
        _ => known == raw,
    }
}

/// Takes the answers from a question that this SalmOS doesn't understand.
fn question(raw: &mut Value) {
    if is_understood(raw) {
        return;
    }
    let action = Some(word(raw, "action")).filter(|action| !action.is_empty());
    let action = action.unwrap_or_else(|| tr("A question of a newer SalmOS").into());
    let detail = tr("Update SalmOS here to see all of it and answer it.");
    *raw = json!(UiNode::Permission {
        id: String::new(),
        actor: word(raw, "actor"),
        run: word(raw, "run"),
        action,
        because: String::new(),
        detail: detail.into(),
        words: None,
        lasting: String::new(),
        trust: String::new(),
        diff: Vec::new(),
    });
}

/// Keeps the fields of a struct that can be read, and in a list or a map the entries that can. The others get the value
/// that they have in an empty one.
fn keep_readable<T: Default + Serialize + DeserializeOwned>(raw: &mut Value) {
    let Ok(Value::Object(empty)) = serde_json::to_value(T::default()) else { return };
    let Some(fields) = raw.as_object_mut() else { return };
    let is_good = |key: &str, value: Value| {
        let mut probe: Map<String, Value> = empty.clone();
        probe.insert(key.into(), value);
        T::deserialize(Value::Object(probe)).is_ok()
    };
    fields.retain(|key, value| {
        if is_good(key, value.clone()) {
            return true;
        }
        match value {
            Value::Array(items) => items.retain(|item| is_good(key, json!([item]))),
            Value::Object(entries) => {
                entries.retain(|name, entry| is_good(key, json!({ name: entry })));
            }
            _ => return false,
        }
        is_good(key, value.clone())
    });
    for (key, value) in empty.clone() {
        fields.entry(key).or_insert(value);
    }
}

#[cfg(test)]
mod tests;
