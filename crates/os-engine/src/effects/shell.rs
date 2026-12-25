//! Runs one shell command to its end. Called on a background thread.

use std::env;
use std::io::Read;
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::path::Path;
use std::process::{Command, ExitStatus, Stdio};
use std::sync::mpsc::{RecvTimeoutError, SyncSender, sync_channel};
use std::thread;
use std::time::{Duration, Instant};

use os_core::OsError;
use serde_json::{Value, json};

/// More output than this per stream is thrown away.
const MAX_OUTPUT_BYTES: usize = 64 * 1024;
/// All that a command gets of the OS's own environment. API keys and other secrets stay here.
const ENVIRONMENT: [&str; 6] = ["PATH", "HOME", "LANG", "TERM", "USER", "TMPDIR"];
/// The exit code of a command that took too long, as in the `timeout` program.
const TIMED_OUT: i32 = 124;

enum Event {
    Stdout(Vec<u8>),
    Stderr(Vec<u8>),
    Exited(ExitStatus),
}

/// Runs `command` with `sh` in `folder` and returns the payload of `shell_done`.
///
/// The command ends when everything that it started has ended. After `timeout`, all of it is
/// stopped and the code is 124.
pub fn run(command: &str, folder: &Path, timeout: Duration) -> Result<Value, OsError> {
    let mut child = Command::new("sh")
        .args(["-c", command])
        .current_dir(folder)
        .env_clear()
        .envs(ENVIRONMENT.into_iter().filter_map(|name| Some((name, env::var_os(name)?))))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .process_group(0)
        .spawn()
        .map_err(|error| OsError::Invalid(format!("can't start a shell: {error}")))?;
    let group = child.id();
    let deadline = Instant::now() + timeout;

    // The short queue makes a command that floods us wait, instead of filling the memory.
    let (sender, events) = sync_channel(16);
    if let Some(stream) = child.stdout.take() {
        forward(stream, Event::Stdout, sender.clone());
    }
    if let Some(stream) = child.stderr.take() {
        forward(stream, Event::Stderr, sender.clone());
    }
    thread::spawn(move || {
        if let Ok(status) = child.wait() {
            let _ = sender.send(Event::Exited(status));
        }
    });

    let (mut stdout, mut stderr, mut code) = (Vec::new(), Vec::new(), None);
    loop {
        let time_left = deadline.saturating_duration_since(Instant::now());
        let event = if time_left.is_zero() {
            Err(RecvTimeoutError::Timeout)
        } else {
            events.recv_timeout(time_left)
        };
        match event {
            Ok(Event::Stdout(bytes)) => stdout.extend(bytes),
            Ok(Event::Stderr(bytes)) => stderr.extend(bytes),
            Ok(Event::Exited(status)) => code = Some(exit_code(status)),
            Err(RecvTimeoutError::Disconnected) => break,
            Err(RecvTimeoutError::Timeout) => {
                stop_group(group);
                code = Some(TIMED_OUT);
                stderr.extend(format!("\nstopped after {} s", timeout.as_secs()).bytes());
                break;
            }
        }
        stdout.truncate(MAX_OUTPUT_BYTES);
        stderr.truncate(MAX_OUTPUT_BYTES);
    }
    Ok(json!({
        "command": command,
        "stdout": String::from_utf8_lossy(&stdout),
        "stderr": String::from_utf8_lossy(&stderr),
        "code": code,
    }))
}

/// Sends everything from `stream` as events, until it closes or nobody listens anymore.
fn forward(
    mut stream: impl Read + Send + 'static,
    as_event: fn(Vec<u8>) -> Event,
    events: SyncSender<Event>,
) {
    thread::spawn(move || {
        let mut buffer = [0; 8 * 1024];
        while let Ok(length @ 1..) = stream.read(&mut buffer) {
            if events.send(as_event(buffer[..length].to_vec())).is_err() {
                break;
            }
        }
    });
}

/// A command that a signal stopped has no code of its own. Shells report 128 plus the signal.
fn exit_code(status: ExitStatus) -> i32 {
    status.code().unwrap_or_else(|| 128 + status.signal().unwrap_or(0))
}

/// Stops the shell and every program it started. The standard library can only stop one process.
fn stop_group(group: u32) {
    let _ = Command::new("sh")
        .args(["-c", &format!("kill -s KILL -- -{group}")])
        .stderr(Stdio::null())
        .status();
}

#[cfg(test)]
mod tests {
    use super::*;

    const LONG: Duration = Duration::from_secs(20);

    #[test]
    fn a_command_returns_its_output_and_code() {
        let folder = tempfile::tempdir().unwrap();
        let result = run("echo out; echo err >&2; exit 3", folder.path(), LONG).unwrap();
        assert_eq!(result["stdout"], "out\n");
        assert_eq!(result["stderr"], "err\n");
        assert_eq!(result["code"], 3);
    }

    #[test]
    fn a_command_does_not_see_the_environment_of_the_os() {
        assert!(env::var_os("CARGO_MANIFEST_DIR").is_some(), "cargo sets this for tests");
        let folder = tempfile::tempdir().unwrap();
        let result = run("env", folder.path(), LONG).unwrap();
        let names = result["stdout"].as_str().unwrap().lines().filter_map(|l| l.split('=').next());
        // The shell itself sets these.
        let from_the_shell = ["PWD", "OLDPWD", "SHLVL", "_"];
        for name in names {
            assert!(ENVIRONMENT.contains(&name) || from_the_shell.contains(&name), "{name}");
        }
    }

    #[test]
    fn a_slow_command_is_stopped_with_everything_it_started() {
        let folder = tempfile::tempdir().unwrap();
        run("mkfifo pipe", folder.path(), LONG).unwrap();
        let pipe = folder.path().join("pipe");
        // Reading a named pipe ends when the last process that writes to it is gone.
        let everything_ended = thread::spawn(move || std::fs::read(pipe).unwrap());

        let started = Instant::now();
        let command = "sleep 60 > pipe & echo started; sleep 60";
        let result = run(command, folder.path(), Duration::from_millis(500)).unwrap();
        everything_ended.join().unwrap();
        assert!(started.elapsed() < Duration::from_secs(30));
        assert_eq!(result["stdout"], "started\n");
        assert_eq!(result["code"], TIMED_OUT);
    }

    #[test]
    fn a_flood_of_output_is_cut() {
        let folder = tempfile::tempdir().unwrap();
        let result = run("yes | head -c 1000000", folder.path(), LONG).unwrap();
        assert_eq!(result["stdout"].as_str().unwrap().len(), MAX_OUTPUT_BYTES);
        assert_eq!(result["code"], 0);
    }
}
