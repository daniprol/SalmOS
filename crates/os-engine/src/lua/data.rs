//! Moves data between Rust and Lua: models, widget trees, messages and commands.
//!
//! A model is plain data, so it can be saved, undone and shown to an agent. Lua has one kind of
//! table where JSON has lists and objects, so these rules decide:
//!
//! - A table with the keys 1 to n is a list, and a table with only text keys is an object.
//!   Anything else, a function for example, is an error that names the place.
//! - An empty table is saved as an empty list. In Lua the two are the same.
//! - A whole number is saved without a fraction, so `10 / 2` is shown as `5` and not as `5.0`.
//!
//! Lua counts from 1 and the rest of the OS counts from 0. This file is the only place that
//! converts: `selected_index`, `selected`, `drops` and `tone_column` in widgets, `first` in a `Feed`, `show` in a `Document`,
//! `at` in its steps, `from` and `at` for its words, and `index`, `close`, `series`, `selected` and `selection` in the payload of messages, or `first` with a
//! `count`.

use mlua::serde::SerializeOptions;
use mlua::{Lua, LuaSerdeExt, Table, Value as LuaValue};
use os_core::{Command, Message, OsError, UiNode};
use serde_json::{Map, Value, json};

use crate::taking::keep_folders;

use super::sandbox::readable;

const MAX_DEPTH: usize = 100;
/// The most that one value may take once it is outside the sandbox and its memory limit.
const MAX_BYTES: usize = 32 * 1024 * 1024;
/// What one number, flag or table counts for.
const ENTRY_BYTES: usize = 32;

pub fn to_lua(lua: &Lua, value: &Value) -> Result<LuaValue, OsError> {
    let options = SerializeOptions::new()
        .set_array_metatable(false)
        .serialize_none_to_null(false)
        .serialize_unit_to_null(false);
    lua.to_value_with(value, options).map_err(readable)
}

/// `name` is what error messages call the value, such as `model`.
pub fn from_lua(value: LuaValue, name: &str) -> Result<Value, OsError> {
    let mut reader = Reader { path: vec![name.to_string()], bytes_left: MAX_BYTES };
    reader
        .read(value)
        .map_err(|problem| OsError::Lua(format!("`{}` {problem}", reader.path.join("."))))
}

pub fn message_to_lua(lua: &Lua, message: &Message) -> Result<LuaValue, OsError> {
    let mut fields = match &message.payload {
        Value::Object(fields) => fields.clone(),
        Value::Null => Map::new(),
        other => Map::from_iter([("value".to_string(), other.clone())]),
    };
    shift_positions(&mut fields, 1);
    fields.insert("type".into(), json!(message.msg_type));
    fields.insert("actor".into(), json!(message.actor));
    to_lua(lua, &Value::Object(fields))
}

pub fn view_to_lua(lua: &Lua, view: &UiNode) -> Result<LuaValue, OsError> {
    let mut view = view.clone();
    // A script can't choose where files go.
    keep_folders(&mut view, None);
    let mut tree = serde_json::to_value(view)?;
    shift_selections(&mut tree, 1);
    to_lua(lua, &tree)
}

/// Expects a tree that was checked by `dsl.lua`, which gives better error messages.
pub fn view_from_lua(tree: LuaValue) -> Result<UiNode, OsError> {
    let mut tree = from_lua(tree, "view")?;
    shift_selections(&mut tree, -1);
    let view: UiNode = serde_json::from_value(tree)?;
    if view.contains_os_only() {
        return Err(OsError::Denied("only the OS may ask for permission".into()));
    }
    if !matches!(view, UiNode::Window { .. }) {
        return Err(OsError::Lua("`view` must return a Window".into()));
    }
    Ok(view)
}

/// Expects a list that was checked by `dsl.lua`.
pub fn commands_from_lua(commands: LuaValue) -> Result<Vec<Command>, OsError> {
    let mut commands = from_lua(commands, "commands")?;
    for command in commands.as_array_mut().into_iter().flatten() {
        for step in command.get_mut("steps").and_then(Value::as_array_mut).into_iter().flatten() {
            step.as_object_mut().into_iter().for_each(|step| shift(step, "at", -1));
        }
        if let Some(fields) = command.as_object_mut() {
            shift_spots(fields, "from", -1);
            for name in ["replace", "take_back", "style", "comment"] {
                let inside = fields.get_mut(name).and_then(Value::as_object_mut);
                inside.into_iter().for_each(|inside| shift_spots(inside, "at", -1));
            }
        }
        let Some(payload) = command.get_mut("payload") else { continue };
        match payload {
            Value::Object(fields) => shift_positions(fields, -1),
            _ => *payload = json!({}),
        }
    }
    Ok(serde_json::from_value(commands)?)
}

fn shift_selections(node: &mut Value, by: i64) {
    let Some(fields) = node.as_object_mut() else { return };
    shift(fields, "selected_index", by);
    shift(fields, "tone_column", by);
    shift_all(fields, "selected", by);
    shift_all(fields, "drops", by);
    if fields.get("type").is_some_and(|name| name == "feed") {
        shift(fields, "first", by);
    }
    shift_spots(fields, "show", by);
    for side in ["left", "right"] {
        if let Some(child) = fields.get_mut(side) {
            shift_selections(child, by);
        }
    }
    for child in fields.get_mut("children").and_then(Value::as_array_mut).into_iter().flatten() {
        shift_selections(child, by);
    }
}

/// In the payload of a message. A feed that needs rows says which ones with `first` and `count`.
pub fn shift_positions(payload: &mut Map<String, Value>, by: i64) {
    for name in ["index", "close", "series"] {
        shift(payload, name, by);
    }
    shift_all(payload, "selected", by);
    shift_spots(payload, "selection", by);
    for title in payload.get_mut("titles").and_then(Value::as_array_mut).into_iter().flatten() {
        title.as_object_mut().into_iter().for_each(|title| shift(title, "line", by));
    }
    for comment in payload.get_mut("comments").and_then(Value::as_array_mut).into_iter().flatten() {
        let Some(comment) = comment.as_object_mut() else { continue };
        shift(comment, "line", by);
        shift_spots(comment, "selection", by);
    }
    if payload.contains_key("count") {
        shift(payload, "first", by);
    }
}

/// The two ends of what is selected in a document.
fn shift_spots(fields: &mut Map<String, Value>, key: &str, by: i64) {
    for end in ["from", "to"] {
        let spot =
            fields.get_mut(key).and_then(|it| it.get_mut(end)).and_then(Value::as_object_mut);
        if let Some(spot) = spot {
            shift(spot, "line", by);
            shift(spot, "letter", by);
        }
    }
}

fn shift(fields: &mut Map<String, Value>, key: &str, by: i64) {
    fields.get_mut(key).into_iter().for_each(|position| move_by(position, by));
}

/// The same for a list of positions. A `Preview` has a `selected` that is none.
fn shift_all(fields: &mut Map<String, Value>, key: &str, by: i64) {
    let positions = fields.get_mut(key).and_then(Value::as_array_mut);
    positions.into_iter().flatten().for_each(|position| move_by(position, by));
}

fn move_by(position: &mut Value, by: i64) {
    if let Some(number) = position.as_i64() {
        *position = json!(number.saturating_add(by));
    }
}

/// Reads one Lua value, remembering where it is for the error message.
struct Reader {
    path: Vec<String>,
    bytes_left: usize,
}

impl Reader {
    fn read(&mut self, value: LuaValue) -> Result<Value, String> {
        self.spend(ENTRY_BYTES)?;
        match value {
            LuaValue::Nil => Ok(Value::Null),
            LuaValue::Boolean(flag) => Ok(Value::Bool(flag)),
            LuaValue::Integer(number) => Ok(json!(number)),
            LuaValue::Number(number) if !number.is_finite() => {
                Err(format!("is {number}, which is not a number that can be saved"))
            }
            LuaValue::Number(number) if number.fract() == 0.0 && number.abs() < 2f64.powi(53) => {
                Ok(json!(number as i64))
            }
            LuaValue::Number(number) => Ok(json!(number)),
            LuaValue::String(text) => {
                self.spend(text.as_bytes().len())?;
                Ok(Value::String(text.to_string_lossy()))
            }
            LuaValue::Table(table) => self.read_table(table),
            other => Err(format!("is a {}, which can't be saved", other.type_name())),
        }
    }

    fn read_table(&mut self, table: Table) -> Result<Value, String> {
        if self.path.len() > MAX_DEPTH {
            self.path.truncate(4);
            return Err("is nested too deeply (does a table contain itself?)".into());
        }
        let mut list = Vec::new();
        let mut fields = Map::new();
        for pair in table.pairs::<LuaValue, LuaValue>() {
            let (key, value) = pair.map_err(|error| readable(error).to_string())?;
            let name = match &key {
                LuaValue::Integer(position) => position.to_string(),
                LuaValue::String(name) => name.to_string_lossy(),
                other => return Err(format!("has a {} as a key", other.type_name())),
            };
            self.path.push(name.clone());
            let value = self.read(value)?;
            self.path.pop();
            if let LuaValue::Integer(position) = key {
                list.push((position, value));
            } else {
                self.spend(name.len())?;
                fields.insert(name, value);
            }
        }
        if !fields.is_empty() {
            return match list.first() {
                None => Ok(Value::Object(fields)),
                Some((position, _)) => Err(format!(
                    "has both named fields and the number key {position}; use one kind of key"
                )),
            };
        }
        list.sort_by_key(|(position, _)| *position);
        if list.iter().zip(1..).any(|((position, _), expected)| *position != expected) {
            return Err("is a list with gaps; use the keys 1 to n without holes \
                        (table.remove closes them), or text keys"
                .into());
        }
        Ok(list.into_iter().map(|(_, value)| value).collect())
    }

    fn spend(&mut self, bytes: usize) -> Result<(), String> {
        let left = self.bytes_left.checked_sub(bytes);
        self.bytes_left = left.ok_or("is too large")?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(source: &str) -> Result<Value, String> {
        let lua = Lua::new();
        let value = lua.load(source).eval().unwrap();
        from_lua(value, "model").map_err(|error| error.to_string())
    }

    #[test]
    fn models_survive_a_round_trip() {
        let lua = Lua::new();
        for model in [
            json!({ "items": [], "title": "é", "n": 2, "ratio": 0.5, "on": false }),
            json!({ "rows": [["a", "b"], []], "nested": { "deep": [{ "x": 1 }] } }),
        ] {
            assert_eq!(from_lua(to_lua(&lua, &model).unwrap(), "model").unwrap(), model);
        }
    }

    #[test]
    fn an_empty_table_can_become_a_list_or_an_object_later() {
        let lua = Lua::new();
        let model = to_lua(&lua, &json!({ "a": [], "b": [] })).unwrap();
        lua.globals().set("m", model).unwrap();
        lua.load("for _ in ipairs(m.a) do error() end; m.a[1] = 'x'; m.b.name = 'y'")
            .exec()
            .unwrap();
        let model = from_lua(lua.globals().get("m").unwrap(), "model").unwrap();
        assert_eq!(model, json!({ "a": ["x"], "b": { "name": "y" } }));
    }

    #[test]
    fn whole_numbers_lose_their_fraction() {
        assert_eq!(read("return { 10 / 2, 0.1 }").unwrap(), json!([5, 0.1]));
    }

    #[test]
    fn errors_name_the_place() {
        for (source, expected) in [
            ("return { a = { f = function() end } }", "`model.a.f` is a function"),
            ("return { list = { 1, nil, 3 } }", "`model.list` is a list with gaps"),
            ("return { 1, x = 2 }", "`model` has both named fields and the number key 1"),
            ("return { average = 0 / 0 }", "`model.average` is NaN"),
            ("local t = {} t.t = t return t", "`model.t.t.t` is nested too deeply"),
        ] {
            let error = read(source).unwrap_err();
            assert!(error.contains(expected), "{source}: {error}");
        }
    }

    #[test]
    fn a_small_table_can_not_explode_into_a_huge_value() {
        let source = "local t = { 'x' } for i = 1, 60 do t = { t, t } end return t";
        assert!(read(source).unwrap_err().ends_with("is too large"));
    }
}
