//! `tr("{done} of {total} done", { done = 1, total = 3 })`: a text in the language of the person.

use std::fmt::Display;

use mlua::{Error, Lua, Result, Table};
use os_core::{fill, translation};

/// Rust fills in the values, where the limits of Lua can't reach.
const MAX_TEXT: usize = 10_000;
const MAX_FILLED: usize = 1024 * 1024;

/// Only the apps of SalmOS have translations. For all others `tr` gives the text back.
pub fn install(lua: &Lua) -> Result<()> {
    let tr = lua.create_function(|_, (text, values): (String, Option<Table>)| {
        let words = translation(&text).unwrap_or(&text);
        let Some(values) = values else { return Ok(words.to_string()) };
        let values = values.pairs::<String, String>().collect::<Result<Vec<_>>>()?;
        let longest = values.iter().map(|(_, value)| value.len()).max().unwrap_or_default();
        let filled = words.matches('{').count().saturating_mul(longest);
        if words.len() > MAX_TEXT || filled > MAX_FILLED {
            return Err(Error::runtime("the text of tr is too long"));
        }
        let values: Vec<(&str, &dyn Display)> =
            values.iter().map(|(name, value)| (name.as_str(), value as &dyn Display)).collect();
        Ok(fill(words, &values))
    })?;
    lua.globals().set("tr", tr)
}

#[cfg(test)]
mod tests {
    use crate::lua::sandbox::Sandbox;

    #[test]
    fn a_text_without_a_translation_only_gets_its_values() {
        let sandbox = Sandbox::new().unwrap();
        let run = |code: &str| sandbox.run::<String>("test", code, ());
        assert_eq!(run("return tr('{n} pigs', { n = 3 })").unwrap(), "3 pigs");
        assert_eq!(run("return tr('pigs')").unwrap(), "pigs");
    }

    #[test]
    fn a_text_cannot_grow_without_limit() {
        let sandbox = Sandbox::new().unwrap();
        let code = "return tr(('{a}'):rep(100000), { a = ('x'):rep(100000) })";
        let problem = sandbox.run::<String>("test", code, ()).unwrap_err();
        assert!(problem.to_string().contains("too long"), "{problem}");
    }
}
