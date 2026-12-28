//! `--env-file`: variables from a file, so that nobody has to write them before each command. The file is only
//! data, no shell runs it, and what is in it never shows up in an error: it may be a key.
//!
//! ```text
//! # A comment
//! SALMOS_MODEL=gpt-6-luna      # another one
//! export SALMOS_BRAIN_KEY = "a key with a # in it"
//! ```
//!
//! The variables are only for the gateway. They don't become variables of this program, so the commands that
//! an agent runs can't see them.

use std::collections::BTreeMap;
use std::path::Path;

use os_core::OsError;

#[derive(Default)]
pub struct EnvFile(BTreeMap<String, String>);

impl EnvFile {
    pub fn read(path: &Path) -> Result<Self, OsError> {
        let problem =
            |text: String| OsError::Invalid(format!("--env-file {}: {text}", path.display()));
        let text = std::fs::read_to_string(path).map_err(|error| problem(error.to_string()))?;
        parse(&text).map(EnvFile).map_err(problem)
    }

    /// A variable that is not empty.
    pub fn get(&self, name: &str) -> Option<String> {
        self.0.get(name).filter(|value| !value.is_empty()).cloned()
    }
}

/// The last line about a variable counts, as in a shell.
fn parse(text: &str) -> Result<BTreeMap<String, String>, String> {
    let mut variables = BTreeMap::new();
    // Some editors on Windows begin a file with this sign.
    for (number, line) in (1..).zip(text.trim_start_matches('\u{feff}').lines()) {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let (name, value) =
            line.split_once('=').ok_or_else(|| format!("line {number} is not like NAME=value"))?;
        let name = name.trim();
        let name = name.strip_prefix("export ").unwrap_or(name).trim();
        let is_letter = |letter: char| letter.is_ascii_alphanumeric() || letter == '_';
        if name.is_empty() || !name.chars().all(is_letter) {
            return Err(format!("line {number} has no name of a variable before the ="));
        }
        let value = read_value(value.trim()).map_err(|error| format!("line {number} {error}"))?;
        variables.insert(name.into(), value);
    }
    Ok(variables)
}

/// A text in quotes stays as it is. Without them, it ends before a comment.
fn read_value(text: &str) -> Result<String, &'static str> {
    let Some(quote) = text.chars().next().filter(|first| matches!(first, '"' | '\'')) else {
        let comment = text.char_indices().find(|(at, letter)| {
            *letter == '#' && text[..*at].chars().last().is_none_or(char::is_whitespace)
        });
        return Ok(text[..comment.map_or(text.len(), |(at, _)| at)].trim_end().into());
    };
    let (value, rest) = text[1..].split_once(quote).ok_or("has no quote at the end")?;
    let rest = rest.trim_start();
    if !rest.is_empty() && !rest.starts_with('#') {
        return Err("has something after the quote at the end");
    }
    Ok(value.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_can_be_written_in_many_ways() {
        let text = "\u{feff}# Azure\r\n\r\n  A=https://a.example/v1?x=1  \r\nexport B = 'two words' # why\n\
                    C=\"a # b\"\nD=a#b # c\nE=\nF= # nothing\nA_1=first\nA_1=last";
        let expected = [
            ("A", "https://a.example/v1?x=1"),
            ("A_1", "last"),
            ("B", "two words"),
            ("C", "a # b"),
            ("D", "a#b"),
            ("E", ""),
            ("F", ""),
        ];
        let found = parse(text).unwrap();
        let found: Vec<_> =
            found.iter().map(|(name, value)| (name.as_str(), value.as_str())).collect();
        assert_eq!(found, expected);
        assert_eq!(EnvFile(parse(text).unwrap()).get("E"), None, "an empty one is none");
    }

    #[test]
    fn nothing_is_run_or_filled_in() {
        let found = parse("A=$HOME\nB=$(id)\nC=`id`").unwrap();
        assert_eq!(found.into_values().collect::<Vec<_>>(), ["$HOME", "$(id)", "`id`"]);
    }

    #[test]
    fn a_bad_line_is_named_and_not_shown() {
        for (line, reason) in [
            ("sk-secret", "is not like"),
            ("sk-secret=", "no name"),
            ("=sk-secret", "no name"),
            ("KEY='sk-secret", "no quote"),
            ("KEY=\"a\" sk-secret", "after the quote"),
        ] {
            let error = parse(&format!("A=1\n{line}")).unwrap_err();
            assert!(error.contains("line 2") && error.contains(reason), "{error}");
            assert!(!error.contains("secret"), "{error}");
        }
    }

    #[test]
    fn a_missing_file_is_named() {
        let error = EnvFile::read(Path::new("not/there.env")).err().unwrap().to_string();
        assert!(error.contains("--env-file") && error.contains("there.env"), "{error}");
    }
}
