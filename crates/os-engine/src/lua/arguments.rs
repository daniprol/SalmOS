//! What a Lua library function written in Rust was called with. Reading an argument follows
//! Lua's own rules, and so do the messages about wrong ones: numbers count as text, `"3"` counts
//! as a number, and an error says which line of the app made the call.

use mlua::{Error, Lua, LuaString, MultiValue, Value};

pub struct Arguments<'a> {
    pub lua: &'a Lua,
    /// What the messages call the function, such as `find`.
    function: &'static str,
    values: MultiValue,
}

impl<'a> Arguments<'a> {
    pub fn new(lua: &'a Lua, function: &'static str, values: MultiValue) -> Arguments<'a> {
        Arguments { lua, function, values }
    }

    pub fn count(&self) -> usize {
        self.values.len()
    }

    /// Arguments count from 1. One that is missing reads as nil.
    pub fn value(&self, number: usize) -> Value {
        self.values.get(number - 1).cloned().unwrap_or(Value::Nil)
    }

    pub fn is_true(&self, number: usize) -> bool {
        !matches!(self.value(number), Value::Nil | Value::Boolean(false))
    }

    pub fn text(&self, number: usize) -> mlua::Result<LuaString> {
        let text = self.lua.coerce_string(self.value(number))?;
        text.ok_or_else(|| self.wrong_type(number, "string"))
    }

    pub fn text_or(&self, number: usize, default: &str) -> mlua::Result<LuaString> {
        if self.value(number).is_nil() {
            return self.lua.create_string(default);
        }
        self.text(number)
    }

    pub fn whole(&self, number: usize) -> mlua::Result<i64> {
        let value = self.value(number);
        if let Some(whole) = self.lua.coerce_integer(value.clone())? {
            return Ok(whole);
        }
        Err(match self.lua.coerce_number(value)? {
            Some(_) => self.wrong(number, "number has no integer representation"),
            None => self.wrong_type(number, "number"),
        })
    }

    pub fn whole_or(&self, number: usize, default: i64) -> mlua::Result<i64> {
        if self.value(number).is_nil() { Ok(default) } else { self.whole(number) }
    }

    pub fn wrong_type(&self, number: usize, expected: &str) -> Error {
        let found = match self.values.get(number - 1) {
            None => "no value",
            Some(value) => type_name(value),
        };
        self.wrong(number, &format!("{expected} expected, got {found}"))
    }

    pub fn wrong(&self, number: usize, problem: &str) -> Error {
        let function = self.function;
        // In `text:find(5)` the 5 is the first argument for the reader and the second for Lua.
        let called_as = self.lua.inspect_stack(0, |call| call.names().name_what);
        let number = if called_as == Some(Some("method")) { number - 1 } else { number };
        if number == 0 {
            return self.error(&format!("calling '{function}' on bad self ({problem})"));
        }
        self.error(&format!("bad argument #{number} to '{function}' ({problem})"))
    }

    pub fn error(&self, message: &str) -> Error {
        error_at_call(self.lua, message)
    }
}

/// An error for a Rust function to return. It starts with the place where Lua called the
/// function, as in `notes.lua:12: ...`.
pub fn error_at_call(lua: &Lua, message: &str) -> Error {
    let place = lua.inspect_stack(1, |caller| {
        let file = caller.source().short_src?.into_owned();
        Some(format!("{file}:{}: ", caller.current_line()?))
    });
    Error::runtime(place.flatten().unwrap_or_default() + message)
}

/// The name of a type as Lua code knows it.
pub fn type_name(value: &Value) -> &'static str {
    if value.is_integer() { "number" } else { value.type_name() }
}
