//! The functions that `tests.lua` can use: `test`, `assert`, `equals` and `print`. The app itself is
//! in [`super::handle`].

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::rc::Rc;

use mlua::{Function, MultiValue, Value as LuaValue, Variadic};
use os_core::OsError;
use serde_json::Value;

use super::problems::short;
use crate::lua::data::from_lua;
use crate::lua::error_at_call;
use crate::lua::sandbox::{Sandbox, readable};

const MAX_PRINTED: usize = 40;
/// How much of a printed line, and of a compared value, is shown.
const MAX_CHARS: usize = 300;

/// What the tests say while they run.
#[derive(Default)]
pub struct Notebook {
    /// Each with its name.
    pub tests: Vec<(String, Function)>,
    /// The name of the test that runs now.
    pub test: String,
    pub printed: Vec<String>,
    /// The files that `app:same_as_task` found to be the same.
    pub same_as_task: BTreeSet<String>,
}

pub fn install(sandbox: &Sandbox, notebook: &Rc<RefCell<Notebook>>) -> Result<(), OsError> {
    add_functions(sandbox, notebook).map_err(readable)
}

fn add_functions(sandbox: &Sandbox, notebook: &Rc<RefCell<Notebook>>) -> mlua::Result<()> {
    let (lua, globals) = (sandbox.lua(), sandbox.lua().globals());

    let book = notebook.clone();
    let test = lua.create_function(move |_, (name, body): (String, Function)| {
        book.borrow_mut().tests.push((name, body));
        Ok(())
    })?;
    globals.raw_set("test", test)?;

    let book = notebook.clone();
    let print = lua.create_function(move |_, values: Variadic<LuaValue>| {
        let mut book = book.borrow_mut();
        if book.printed.len() < MAX_PRINTED {
            let words: Vec<String> = values.iter().map(describe).collect();
            let line = format!("{}: {}", book.test, words.join(" "));
            book.printed.push(short(&line, MAX_CHARS));
        } else if book.printed.len() == MAX_PRINTED {
            book.printed.push("… and more".into());
        }
        Ok(())
    })?;
    globals.raw_set("print", print)?;

    // The original says nothing about the line.
    let assert = lua.create_function(|lua, values: MultiValue| {
        if values
            .front()
            .is_some_and(|value| !matches!(value, LuaValue::Nil | LuaValue::Boolean(false)))
        {
            return Ok(values);
        }
        let message = values.get(1).filter(|message| !message.is_nil()).map(describe);
        Err(error_at_call(lua, &message.unwrap_or_else(|| "this is not true".into())))
    })?;
    globals.raw_set("assert", assert)?;

    let equals = lua.create_function(|lua, (actual, expected): (LuaValue, LuaValue)| {
        let read =
            |value, name| from_lua(value, name).map_err(|e| error_at_call(lua, &e.to_string()));
        let (actual, expected) = (read(actual, "actual")?, read(expected, "expected")?);
        match difference(&actual, &expected, String::new()) {
            Some(difference) => Err(error_at_call(lua, &difference)),
            None => Ok(()),
        }
    })?;
    globals.raw_set("equals", equals)
}

/// A value as a person would write it. A table is JSON.
fn describe(value: &LuaValue) -> String {
    match value {
        LuaValue::Table(_) => match from_lua(value.clone(), "table") {
            Ok(value) => value.to_string(),
            Err(error) => error.to_string(),
        },
        _ => value.to_string().unwrap_or_default(),
    }
}

/// The first place where two values differ, in words. `place` is where they are, such as
/// `.trips[1]`.
fn difference(actual: &Value, expected: &Value, place: String) -> Option<String> {
    if actual == expected || is_empty(actual) && is_empty(expected) {
        return None;
    }
    match (actual, expected) {
        (Value::Object(left), Value::Object(right)) => {
            let names = left.keys().chain(right.keys().filter(|name| !left.contains_key(*name)));
            let of = |fields: &serde_json::Map<String, Value>, name: &String| {
                fields.get(name).cloned().unwrap_or_default()
            };
            names.into_iter().find_map(|name| {
                difference(&of(left, name), &of(right, name), format!("{place}.{name}"))
            })
        }
        (Value::Array(left), Value::Array(right)) if left.len() == right.len() => {
            let pairs = (1..).zip(left.iter().zip(right));
            pairs.into_iter().find_map(|(position, (left, right))| {
                difference(left, right, format!("{place}[{position}]"))
            })
        }
        _ => {
            let place = if place.is_empty() { String::new() } else { format!("at `{place}`: ") };
            let show = |value: &Value| match value {
                Value::Null => "nil".into(),
                value => short(&value.to_string(), MAX_CHARS),
            };
            Some(format!("{place}it is {}, and not {}", show(actual), show(expected)))
        }
    }
}

/// In Lua an empty list and an empty table with names are the same.
fn is_empty(value: &Value) -> bool {
    match value {
        Value::Array(items) => items.is_empty(),
        Value::Object(fields) => fields.is_empty(),
        _ => false,
    }
}
