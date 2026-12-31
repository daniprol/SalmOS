//! Reads the words of PDFs, and makes pictures of pages and photos for language models.
//!
//! Such files come from anywhere, so a second `salmos` program reads each one, see [`apart`].
//!
//! - this file: starts the reader and waits for its answer.
//! - [`reading`]: what the reader does.
//! - [`words`]: the letters of a page.
//! - [`layout`]: how letters at places become lines of text.

mod layout;
mod reading;
#[cfg(test)]
mod tests;
mod words;

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::time::Duration;

use os_core::{OsError, Paper, PaperReader, Want, tr};
use serde_json::{Value, json};

use crate::apart;

/// The first argument of the program when it is the reader. The second one is what somebody wants.
pub const READER: &str = "read-paper";

const TIMEOUT: Duration = Duration::from_secs(40);
/// Of an answer, with a few pictures in it.
const MAX_ANSWER: u64 = 64 * 1024 * 1024;

const WORDS: &str = "words";
const WORDS_OR_PICTURES: &str = "words-or-pictures";

/// `program` is the path of `salmos` itself.
pub fn connect(program: PathBuf) -> PaperReader {
    Arc::new(move |path, want| {
        let mut command = Command::new(&program);
        let want = match want {
            Want::Words => WORDS.into(),
            Want::WordsOrPictures => WORDS_OR_PICTURES.into(),
            Want::Page(page) => page.to_string(),
        };
        command.args([READER, &want]);
        read(command, path)
    })
}

/// Reads `path` with the reader that `command` starts.
fn read(command: Command, path: &Path) -> Result<Paper, OsError> {
    let answer = apart::read(command, path, TIMEOUT, MAX_ANSWER)?;
    let broken = |_| OsError::File(tr("this file is broken").into());
    let answer: Value = serde_json::from_slice(&answer).map_err(broken)?;
    match answer["error"].as_str() {
        Some(problem) => Err(OsError::File(problem.into())),
        None => serde_json::from_value(answer).map_err(broken),
    }
}

/// The other side: reads a file from stdin and writes the answer to stdout.
pub fn read_from_stdin(want: &str) -> std::io::Result<()> {
    apart::limit_myself(TIMEOUT)?;
    let want = match want {
        WORDS => Want::Words,
        WORDS_OR_PICTURES => Want::WordsOrPictures,
        page => Want::Page(page.parse().unwrap_or_default()),
    };
    let answer = match reading::read(apart::input()?, want) {
        Ok(paper) => json!(paper),
        Err(problem) => json!({ "error": problem }),
    };
    writeln!(std::io::stdout().lock(), "{answer}")
}
