//! The functions of Lua's `string` library that could run for hours inside C, where the limits
//! of the sandbox don't reach: `find`, `match`, `gmatch`, `gsub` and `rep`. These do the same as
//! the originals, but they count their steps on the meter of the sandbox.

use std::cell::Cell;
use std::rc::Rc;

use mlua::{Error, Lua, MultiValue, Table, Value};

use super::arguments::Arguments;
use super::gsub::gsub;
use super::pattern::{Captured, Matcher, PatternError};
use crate::lua::meter::{Meter, TooLong};
use crate::lua::sandbox::MAX_MEMORY;

type StringFunction = fn(&Arguments, &Rc<Meter>) -> mlua::Result<MultiValue>;

pub fn install(lua: &Lua, meter: &Rc<Meter>) -> mlua::Result<()> {
    let library: Table = lua.globals().get("string")?;
    let functions: [(&'static str, StringFunction); 5] =
        [("find", find), ("match", first_match), ("gmatch", gmatch), ("gsub", gsub), ("rep", rep)];
    for (name, function) in functions {
        let meter = meter.clone();
        let call = lua.create_function(move |lua, values: MultiValue| {
            function(&Arguments::new(lua, name, values), &meter)
        })?;
        library.set(name, call)?;
    }
    Ok(())
}

/// `string.find(text, pattern, init, plain)` returns the start, the end and the captures.
fn find(arguments: &Arguments, meter: &Rc<Meter>) -> mlua::Result<MultiValue> {
    let (text, pattern) = (arguments.text(1)?, arguments.text(2)?);
    let (text, pattern) = (&*text.as_bytes(), &*pattern.as_bytes());
    let from = start_index(arguments.whole_or(3, 1)?, text.len());
    if from > text.len() {
        return arguments.lua.pack_multi(Value::Nil);
    }
    if arguments.is_true(4) || is_plain(pattern) {
        return match find_plain(text, pattern, from, meter)? {
            Some(start) => arguments.lua.pack_multi((start + 1, start + pattern.len())),
            None => arguments.lua.pack_multi(Value::Nil),
        };
    }
    let (anchored, pattern) = split_anchor(pattern);
    let mut matcher = Matcher::new(text, pattern, meter);
    let last = if anchored { from } else { text.len() };
    for start in from..=last {
        if let Some(end) = match_at(arguments, &mut matcher, start)? {
            let mut results = arguments.lua.pack_multi((start + 1, end))?;
            if matcher.capture_count() > 0 {
                results.extend(captures(arguments, &matcher)?);
            }
            return Ok(results);
        }
    }
    arguments.lua.pack_multi(Value::Nil)
}

/// `string.match(text, pattern, init)` returns the captures, or the whole match without any.
fn first_match(arguments: &Arguments, meter: &Rc<Meter>) -> mlua::Result<MultiValue> {
    let (text, pattern) = (arguments.text(1)?, arguments.text(2)?);
    let (text, pattern) = (&*text.as_bytes(), &*pattern.as_bytes());
    let from = start_index(arguments.whole_or(3, 1)?, text.len());
    let (anchored, pattern) = split_anchor(pattern);
    let mut matcher = Matcher::new(text, pattern, meter);
    let last = if anchored { from.min(text.len()) } else { text.len() };
    for start in from..=last {
        if match_at(arguments, &mut matcher, start)?.is_some() {
            return captures(arguments, &matcher);
        }
    }
    arguments.lua.pack_multi(Value::Nil)
}

/// `string.gmatch(text, pattern, init)` returns a function that finds the next match. A `^` in
/// front has no special meaning here.
fn gmatch(arguments: &Arguments, meter: &Rc<Meter>) -> mlua::Result<MultiValue> {
    let (text, pattern) = (arguments.text(1)?, arguments.text(2)?);
    let next_start = Cell::new(start_index(arguments.whole_or(3, 1)?, text.as_bytes().len()));
    let last_end = Cell::new(None);
    let meter = meter.clone();
    let next_match = arguments.lua.create_function(move |lua, values: MultiValue| {
        let arguments = Arguments::new(lua, "gmatch", values);
        let (text, pattern) = (text.as_bytes(), pattern.as_bytes());
        let mut matcher = Matcher::new(&text, &pattern, &meter);
        for start in next_start.get()..=text.len() {
            let Some(end) = match_at(&arguments, &mut matcher, start)? else { continue };
            // An empty match right behind the last one doesn't count.
            if last_end.get() != Some(end) {
                next_start.set(end);
                last_end.set(Some(end));
                return captures(&arguments, &matcher);
            }
        }
        lua.pack_multi(())
    })?;
    arguments.lua.pack_multi(next_match)
}

/// `string.rep(text, count, separator)`
fn rep(arguments: &Arguments, _: &Rc<Meter>) -> mlua::Result<MultiValue> {
    let (text, count) = (arguments.text(1)?, arguments.whole(2)?);
    let separator = arguments.text_or(3, "")?;
    let (text, separator) = (&*text.as_bytes(), &*separator.as_bytes());
    let count = usize::try_from(count).unwrap_or(0);
    if (text.len() + separator.len()).saturating_mul(count) > MAX_MEMORY {
        return Err(Error::MemoryError("not enough memory".into()));
    }
    let mut result = [text, separator].concat().repeat(count);
    result.truncate(result.len().saturating_sub(separator.len()));
    arguments.lua.pack_multi(arguments.lua.create_string(result)?)
}

/// Whether the pattern only stands for itself.
fn is_plain(pattern: &[u8]) -> bool {
    !pattern.iter().any(|special| b"^$*+?.([%-".contains(special))
}

/// The first place at `from` or later where `wanted` stands.
fn find_plain(
    text: &[u8],
    wanted: &[u8],
    from: usize,
    meter: &Meter,
) -> Result<Option<usize>, TooLong> {
    let Some(first) = wanted.first() else { return Ok(Some(from)) };
    let Some(last_start) = text.len().checked_sub(wanted.len()) else { return Ok(None) };
    for start in from..=last_start {
        if text[start] == *first {
            // One comparison is quick, however long, but there can be millions of them.
            meter.spend(1)?;
            meter.check()?;
            if text[start..].starts_with(wanted) {
                return Ok(Some(start));
            }
        }
    }
    Ok(None)
}

/// Where a search begins. `init` counts from 1, or from the end if it is negative.
fn start_index(init: i64, length: usize) -> usize {
    let distance = usize::try_from(init.unsigned_abs()).unwrap_or(usize::MAX);
    if init < 0 { length.saturating_sub(distance) } else { distance.saturating_sub(1) }
}

/// Takes off the `^` which says that the pattern matches only where the search begins.
pub fn split_anchor(pattern: &[u8]) -> (bool, &[u8]) {
    match pattern.strip_prefix(b"^") {
        Some(rest) => (true, rest),
        None => (false, pattern),
    }
}

pub fn match_at(
    arguments: &Arguments,
    matcher: &mut Matcher,
    start: usize,
) -> mlua::Result<Option<usize>> {
    matcher.match_at(start).map_err(|error| explain(arguments, error))
}

/// What a match returns: all captures, or the whole match if the pattern has none.
pub fn captures(arguments: &Arguments, matcher: &Matcher) -> mlua::Result<MultiValue> {
    (0..matcher.capture_count().max(1)).map(|number| capture(arguments, matcher, number)).collect()
}

pub fn capture(arguments: &Arguments, matcher: &Matcher, number: usize) -> mlua::Result<Value> {
    match matcher.capture(number).map_err(|error| explain(arguments, error))? {
        Captured::Text(text) => arguments.lua.create_string(text).map(Value::String),
        Captured::Position(position) => Ok(Value::Integer(position as i64)),
    }
}

pub fn explain(arguments: &Arguments, error: PatternError) -> Error {
    match error {
        PatternError::Invalid(problem) => arguments.error(&problem),
        PatternError::TooLong(too_long) => too_long.into(),
    }
}
