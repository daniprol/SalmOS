//! Opens photos and PDFs for the Viewer.
//!
//! Such files come from anywhere, so a second `salmos` program reads each one, see [`apart`], and answers
//! with pixels.
//!
//! - this file: starts the reader and waits for its answer.
//! - [`decode`]: what the reader does.
//! - [`in_text`]: the same for the pictures in a Word file.

pub(crate) mod decode;
pub mod in_text;
#[cfg(test)]
pub(crate) mod tests;

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::time::Duration;

use os_core::{OpenedPicture, OsError, PictureReader, tr};
use serde_json::json;

use crate::apart;

/// The first argument of the program when it is the reader. The second one is the page.
pub const READER: &str = "read-picture";

/// The pictures are never wider or higher than this. It is enough for a sharp page on a large
/// window, and little enough to send to a remote viewer.
const MAX_SIDE: u32 = 1200;
const TIMEOUT: Duration = Duration::from_secs(20);
/// Longer than any first line of an answer.
const MAX_HEADER: u64 = 4096;

/// `program` is the path of `salmos` itself.
pub fn connect(program: PathBuf) -> PictureReader {
    Arc::new(move |path, page| {
        let mut command = Command::new(&program);
        command.args([READER, &page.to_string()]);
        open(command, path, TIMEOUT)
    })
}

/// Opens `path` with the reader that `command` starts.
fn open(command: Command, path: &Path, timeout: Duration) -> Result<OpenedPicture, OsError> {
    let most = MAX_HEADER + u64::from(MAX_SIDE).pow(2) * 3;
    understand(&apart::read(command, path, timeout, most)?)
}

/// An answer is a line of JSON, and then three bytes for each pixel. A reader that crashed says
/// nothing, or stops in the middle.
fn understand(answer: &[u8]) -> Result<OpenedPicture, OsError> {
    let broken = || OsError::File(tr("this file is broken").into());
    let end = answer.iter().position(|byte| *byte == b'\n').ok_or_else(broken)?;
    let header: serde_json::Value = serde_json::from_slice(&answer[..end])?;
    if let Some(problem) = header["error"].as_str() {
        return Err(OsError::File(problem.into()));
    }
    let mut opened: OpenedPicture = serde_json::from_value(header)?;
    let (rgb, _) = answer[end + 1..].as_chunks::<3>();
    if rgb.len() as u64 != u64::from(opened.picture.w) * u64::from(opened.picture.h) {
        return Err(broken());
    }
    opened.picture.pixels =
        rgb.iter().map(|[r, g, b]| u32::from_be_bytes([0, *r, *g, *b])).collect();
    Ok(opened)
}

/// The other side: reads a file from stdin and writes the answer to stdout.
pub fn read_from_stdin(page: usize) -> std::io::Result<()> {
    apart::limit_myself(TIMEOUT)?;
    let file = apart::input()?;
    let mut stdout = std::io::stdout().lock();
    match decode::decode(file, page) {
        Ok(mut opened) => {
            let pixels = std::mem::take(&mut opened.picture.pixels);
            writeln!(stdout, "{}", json!(opened))?;
            let rgb: Vec<u8> =
                pixels.iter().flat_map(|pixel| pixel.to_be_bytes().into_iter().skip(1)).collect();
            stdout.write_all(&rgb)
        }
        Err(error) => writeln!(stdout, "{}", json!({ "error": error })),
    }
}
