//! Replacements for a few functions of Lua's own library. You can skip this folder: for an app they
//! do exactly what the Lua manual says.
//!
//! They exist because the originals are written in C, where the limits of the sandbox don't
//! reach. One call such as `("a"):rep(1e9)`, or a search for the pattern `.-.-.-.-b`, could keep
//! the whole OS busy for years. These count their steps on the same [`super::meter`] as the
//! app's own code, so they are stopped like any endless loop. The tests run every function next
//! to its original and compare the results.
//!
//! - `string_lib`: `find`, `match`, `gmatch` and `rep`, and `gsub` in a file of its own.
//! - `table_lib`: `insert` and `remove`.
//! - `translate`: the function `tr`, which Lua doesn't have.
//! - `pattern`, with `byte_class`: the matcher behind the string functions.
//! - `arguments`: reads what a function was called with, by Lua's rules.

mod arguments;
mod byte_class;
mod gsub;
mod pattern;
mod string_lib;
mod table_lib;
#[cfg(test)]
mod tests;
mod translate;

use std::rc::Rc;

use mlua::Lua;

use super::meter::Meter;

pub use arguments::error_at_call;

/// Puts the replacements in the place of the originals.
pub fn install(lua: &Lua, meter: &Rc<Meter>) -> mlua::Result<()> {
    string_lib::install(lua, meter)?;
    table_lib::install(lua)?;
    translate::install(lua)
}
