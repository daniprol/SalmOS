//! Reads a file from anywhere in a program of its own.
//!
//! A broken file, or one that somebody made for it, can make a library crash, run for ever or take all the
//! memory. So a second `salmos` program does it: it gets the open file as its input and nothing else, has little
//! time and memory, and answers with bytes. Whatever happens to it, the desktop goes on.
//!
//! [`read`] and [`ask`] are the side of the desktop, and [`limit_myself`] and [`input`] are that of the other program.

use std::fs::File;
use std::io::{Error, Read, Write};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{RecvTimeoutError, channel};
use std::thread;
use std::time::Duration;

use os_core::{OsError, tr, tr_with};

/// Larger files are refused.
const MAX_FILE_BYTES: u64 = 256 * 1024 * 1024;
#[cfg(unix)]
const MAX_MEMORY: u64 = 3 * 1024 * 1024 * 1024;

/// What `command` answers about the file at `path`, at most `most` bytes of it. A program that crashed says
/// nothing, or stops in the middle.
pub fn read(
    mut command: Command,
    path: &Path,
    timeout: Duration,
    most: u64,
) -> Result<Vec<u8>, OsError> {
    let failed = |error: Error| {
        OsError::File(tr_with(
            "can't open `{path}`: {error}",
            &[("path", &path.file_name().unwrap_or_default().display()), ("error", &error)],
        ))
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
    let answer = run(command.stdin(file), None, timeout, most).map_err(failed)?;
    answer.ok_or_else(|| OsError::File(tr("it takes too long to open this file").into()))
}

/// The same for bytes that are in no file.
pub fn ask(
    mut command: Command,
    input: Vec<u8>,
    timeout: Duration,
    most: u64,
) -> Result<Vec<u8>, OsError> {
    let answer = run(command.stdin(Stdio::piped()), Some(input), timeout, most);
    let answer = answer.map_err(|error| OsError::Invalid(error.to_string()))?;
    answer.ok_or_else(|| OsError::Invalid(tr("it takes too long").into()))
}

/// What the program answers. `None` when its time is over.
fn run(
    command: &mut Command,
    input: Option<Vec<u8>>,
    timeout: Duration,
    most: u64,
) -> Result<Option<Vec<u8>>, Error> {
    let mut child = command.env_clear().stdout(Stdio::piped()).stderr(Stdio::null()).spawn()?;
    let stdout = child.stdout.take();
    let stdin = child.stdin.take();
    let writer = thread::spawn(move || {
        if let Some((mut stdin, input)) = stdin.zip(input) {
            // It fails when the program has ended before it has read everything.
            let _ = stdin.write_all(&input);
        }
    });
    let (done, waits) = channel::<()>();
    let guard = thread::spawn(move || {
        let is_late = waits.recv_timeout(timeout) == Err(RecvTimeoutError::Timeout);
        end(child);
        is_late
    });
    let mut answer = Vec::new();
    let read = stdout.map(|stdout| stdout.take(most).read_to_end(&mut answer));
    drop(done);
    let is_late = guard.join().unwrap_or(false);
    // The program has ended, so nothing holds it any more.
    let _ = writer.join();
    if is_late {
        return Ok(None);
    }
    read.transpose()?;
    Ok(Some(answer))
}

/// The program has answered or used up its time.
fn end(mut child: Child) {
    // It fails when the program has ended already.
    let _ = child.kill();
    let _ = child.wait();
}

/// The file or the bytes, for the program that reads them.
pub fn input() -> std::io::Result<Vec<u8>> {
    let mut file = Vec::new();
    std::io::stdin().lock().take(MAX_FILE_BYTES).read_to_end(&mut file)?;
    Ok(file)
}

/// The system ends a program that wants more than this, also when the desktop is gone by then. Its first call.
#[cfg_attr(not(unix), expect(unused_variables, reason = "only the desktop's clock ends it there"))]
pub fn limit_myself(time: Duration) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        use rustix::process::{Resource, Rlimit, setrlimit};
        let most = |most| Rlimit { current: Some(most), maximum: Some(most) };
        setrlimit(Resource::Cpu, most(time.as_secs()))?;
        // Other systems count memory in another way, or not at all.
        if cfg!(target_os = "linux") {
            setrlimit(Resource::As, most(MAX_MEMORY))?;
        }
    }
    Ok(())
}
