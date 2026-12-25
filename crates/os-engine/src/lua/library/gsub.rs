//! `string.gsub(text, pattern, replacement, limit)`, which returns the new text and the number of
//! matches.
//!
//! One difference to the original is left: when the replacement is a function and it raises a
//! table as its error, a `pcall` around the `gsub` gets a text instead of the table.

use std::rc::Rc;

use mlua::{Error, Function, LuaString, MultiValue, Table, Value};

use super::arguments::{Arguments, type_name};
use super::pattern::{Captured, Matcher};
use super::string_lib::{capture, captures, explain, match_at, split_anchor};
use crate::lua::meter::Meter;
use crate::lua::sandbox::MAX_MEMORY;

enum Replacement {
    /// `%0` to `%9` in it stand for the match and its captures.
    Text(LuaString),
    /// These two get the captures, and nil or false from them keeps the original text.
    Table(Table),
    Function(Function),
}

pub fn gsub(arguments: &Arguments, meter: &Rc<Meter>) -> mlua::Result<MultiValue> {
    let (original, pattern) = (arguments.text(1)?, arguments.text(2)?);
    let (text, pattern) = (&*original.as_bytes(), &*pattern.as_bytes());
    let limit = arguments.whole_or(4, text.len() as i64 + 1)?;
    let replacement = read_replacement(arguments)?;
    let (anchored, pattern) = split_anchor(pattern);
    let mut matcher = Matcher::new(text, pattern, meter);

    let mut result = Vec::new();
    let mut changed = false;
    let mut count = 0;
    let mut start = 0;
    let mut last_end = None;
    while count < limit {
        match match_at(arguments, &mut matcher, start)? {
            Some(end) if last_end != Some(end) => {
                count += 1;
                changed |= replace(arguments, &matcher, &replacement, meter, &mut result)?;
                start = end;
                last_end = Some(end);
            }
            _ if start < text.len() => {
                result.push(text[start]);
                start += 1;
            }
            _ => break,
        }
        if anchored {
            break;
        }
    }
    if !changed {
        return arguments.lua.pack_multi((&original, count));
    }
    append(&mut result, &text[start..])?;
    arguments.lua.pack_multi((arguments.lua.create_string(result)?, count))
}

fn read_replacement(arguments: &Arguments) -> mlua::Result<Replacement> {
    match arguments.value(3) {
        Value::Table(table) => Ok(Replacement::Table(table)),
        Value::Function(function) => Ok(Replacement::Function(function)),
        Value::String(_) | Value::Integer(_) | Value::Number(_) => {
            arguments.text(3).map(Replacement::Text)
        }
        _ => Err(arguments.wrong_type(3, "string/function/table")),
    }
}

/// Adds what replaces the last match. Returns false if that is the original text.
fn replace(
    arguments: &Arguments,
    matcher: &Matcher,
    replacement: &Replacement,
    meter: &Meter,
    result: &mut Vec<u8>,
) -> mlua::Result<bool> {
    let new: Value = match replacement {
        Replacement::Text(template) => {
            fill_in(arguments, matcher, &template.as_bytes(), meter, result)?;
            return Ok(true);
        }
        Replacement::Table(table) => table.raw_get(capture(arguments, matcher, 0)?)?,
        Replacement::Function(function) => function.call(captures(arguments, matcher)?)?,
    };
    if matches!(new, Value::Nil | Value::Boolean(false)) {
        append(result, matcher.whole_match())?;
        return Ok(false);
    }
    let kind = type_name(&new);
    let Some(text) = arguments.lua.coerce_string(new)? else {
        return Err(arguments.error(&format!("invalid replacement value (a {kind})")));
    };
    append(result, &text.as_bytes())?;
    Ok(true)
}

fn fill_in(
    arguments: &Arguments,
    matcher: &Matcher,
    template: &[u8],
    meter: &Meter,
    result: &mut Vec<u8>,
) -> mlua::Result<()> {
    let mut rest = template;
    while let Some(escape) = rest.iter().position(|&byte| byte == b'%') {
        meter.spend(1)?;
        append(result, &rest[..escape])?;
        match rest.get(escape + 1) {
            Some(b'%') => append(result, b"%")?,
            Some(b'0') => append(result, matcher.whole_match())?,
            Some(digit @ b'1'..=b'9') => {
                let number = usize::from(digit - b'1');
                match matcher.capture(number).map_err(|error| explain(arguments, error))? {
                    Captured::Text(text) => append(result, text)?,
                    Captured::Position(position) => {
                        append(result, position.to_string().as_bytes())?;
                    }
                }
            }
            _ => return Err(arguments.error("invalid use of '%' in replacement string")),
        }
        rest = &rest[escape + 2..];
    }
    append(result, rest)
}

/// The text is built outside of Lua, so its memory limit is checked here.
fn append(result: &mut Vec<u8>, bytes: &[u8]) -> mlua::Result<()> {
    if result.len() + bytes.len() > MAX_MEMORY {
        return Err(Error::MemoryError("not enough memory".into()));
    }
    result.extend_from_slice(bytes);
    Ok(())
}
