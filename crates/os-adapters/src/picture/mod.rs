//! Opens photos and PDFs for the Viewer.
//!
//! Such files come from anywhere, and a broken one can make a decoder crash, run for ever or take
//! all the memory. So a second `salmos` program reads each one: it gets the open file as its input
//! and nothing else, has little time and memory, and answers with pixels. Whatever happens to it,
//! the desktop goes on.
//!
//! - this file: starts the reader and waits for its answer.
//! - [`decode`]: what the reader does.

mod decode;
#[cfg(test)]
mod tests;

use std::fs::File;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::sync::mpsc::{RecvTimeoutError, channel};
use std::thread;
use std::time::Duration;

use os_core::{OpenedPicture, OsError, PictureReader, tr, tr_with};
use serde_json::json;

/// The first argument of the program when it is the reader. The second one is the page.
pub const READER: &str = "read-picture";

/// The pictures are never wider or higher than this. It is enough for a sharp page on a large
/// window, and little enough to send to a remote viewer.
const MAX_SIDE: u32 = 1200;
/// Larger files are refused.
const MAX_FILE_BYTES: u64 = 256 * 1024 * 1024;
const TIMEOUT: Duration = Duration::from_secs(20);
#[cfg(unix)]
const MAX_MEMORY: u64 = 3 * 1024 * 1024 * 1024;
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
fn open(mut command: Command, path: &Path, timeout: Duration) -> Result<OpenedPicture, OsError> {
    let failed = |error: std::io::Error| {
        OsError::File(tr_with("can't open the picture: {error}", &[("error", &error)]))
    };
    // Anything else, such as a pipe, could wait for ever.
    let details = std::fs::metadata(path).map_err(failed)?;
    if !details.is_file() {
        return Err(OsError::File(tr("this is not a file").into()));
    }
    if details.len() > MAX_FILE_BYTES {
        return Err(OsError::File(tr("the file is larger than 256 MB").into()));
    }
    let file = File::open(path).map_err(failed)?;
    let mut child = command
        .env_clear()
        .stdin(file)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(failed)?;
    let stdout = child.stdout.take();
    let (done, waits) = channel::<()>();
    let guard = thread::spawn(move || {
        let is_late = waits.recv_timeout(timeout) == Err(RecvTimeoutError::Timeout);
        end(child);
        is_late
    });
    let mut answer = Vec::new();
    let most = MAX_HEADER + u64::from(MAX_SIDE).pow(2) * 3;
    let read = stdout.map(|stdout| stdout.take(most).read_to_end(&mut answer));
    drop(done);
    if guard.join().unwrap_or(false) {
        return Err(OsError::File(tr("it takes too long to open this file").into()));
    }
    read.transpose().map_err(failed)?;
    understand(&answer)
}

/// The reader has answered or used up its time.
fn end(mut child: Child) {
    // It fails when the reader has ended already.
    let _ = child.kill();
    let _ = child.wait();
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
    #[cfg(unix)]
    limit_myself()?;
    let mut file = Vec::new();
    std::io::stdin().lock().take(MAX_FILE_BYTES).read_to_end(&mut file)?;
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

/// The system ends a reader that wants more than this, also when the desktop is gone by then.
#[cfg(unix)]
fn limit_myself() -> std::io::Result<()> {
    use rustix::process::{Resource, Rlimit, setrlimit};
    let most = |most| Rlimit { current: Some(most), maximum: Some(most) };
    setrlimit(Resource::Cpu, most(TIMEOUT.as_secs()))?;
    // Other systems count memory in another way, or not at all.
    if cfg!(target_os = "linux") {
        setrlimit(Resource::As, most(MAX_MEMORY))?;
    }
    Ok(())
}
