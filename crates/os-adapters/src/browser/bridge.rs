//! Hands two pipes to Chromium on Windows. There a program can only choose the input and output of a
//! program that it starts, but Chromium wants the numbers of two other handles.
//!
//! So SalmOS starts itself a second time in between: it gets the pipes as its own input and output, and
//! starts Chromium, which inherits them under the same numbers. On Unix the shell does this work.

use std::env;
use std::io;
use std::os::windows::io::AsRawHandle;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// The first argument of the program when it is the bridge. The rest is the command for Chromium.
pub const BRIDGE: &str = "start-browser";

/// No black window appears for the bridge.
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// All that Chromium gets of our environment. API keys and other secrets stay here.
pub const ENVIRONMENT: &[&str] = &[
    "PATH",
    "SystemRoot",
    "SystemDrive",
    "windir",
    "USERPROFILE",
    "USERNAME",
    "APPDATA",
    "LOCALAPPDATA",
    "TEMP",
    "TMP",
    "ProgramData",
    "ProgramFiles",
    "ProgramFiles(x86)",
    "ProgramW6432",
];

/// Edge is part of Windows, so there is always one.
const PLACES: [(&str, &str); 7] = [
    ("ProgramFiles", r"Google\Chrome\Application\chrome.exe"),
    ("ProgramFiles(x86)", r"Google\Chrome\Application\chrome.exe"),
    ("LOCALAPPDATA", r"Google\Chrome\Application\chrome.exe"),
    ("LOCALAPPDATA", r"Chromium\Application\chrome.exe"),
    ("ProgramFiles", r"BraveSoftware\Brave-Browser\Application\brave.exe"),
    ("ProgramFiles(x86)", r"Microsoft\Edge\Application\msedge.exe"),
    ("ProgramFiles", r"Microsoft\Edge\Application\msedge.exe"),
];

pub fn installed() -> impl Iterator<Item = PathBuf> {
    PLACES
        .into_iter()
        .filter_map(|(folder, path)| Some(PathBuf::from(env::var_os(folder)?).join(path)))
}

/// The start of a command for `program`. The caller adds the flags.
pub fn command(program: &Path) -> io::Result<Command> {
    let mut command = Command::new(env::current_exe()?);
    command.arg(BRIDGE).arg(program).creation_flags(CREATE_NO_WINDOW);
    Ok(command)
}

/// The other side: starts Chromium and waits for its end.
pub fn run(mut arguments: impl Iterator<Item = String>) -> io::Result<()> {
    let program = arguments.next().ok_or(io::ErrorKind::InvalidInput)?;
    let (input, output) = (io::stdin().as_raw_handle(), io::stdout().as_raw_handle());
    Command::new(&program)
        .arg(format!("--remote-debugging-io-pipes={},{}", input as usize, output as usize))
        .args(arguments)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .spawn()
        .map_err(|error| io::Error::other(format!("{program}: {error}")))?
        .wait()
        .map(drop)
}
