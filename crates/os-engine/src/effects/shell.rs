//! Runs one shell command to its end. It works on a background thread and can be stopped from
//! another one.

use std::env;
use std::io::Read;
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::path::Path;
use std::process::{Command, ExitStatus, Stdio};
use std::sync::mpsc::{Receiver, SyncSender, sync_channel};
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
/// The exit code of a command that a person stopped, as in every shell.
const STOPPED: i32 = 130;
/// How long a stopped command may clean up behind itself.
const GRACE: Duration = Duration::from_millis(500);

enum Event {
    Stdout(Vec<u8>),
    Stderr(Vec<u8>),
    /// One of the two streams ended.
    Closed,
    Exited(Option<ExitStatus>),
    Stop,
}

/// A command that is about to run, and everything that happens to it.
pub struct Shell {
    sender: SyncSender<Event>,
    events: Receiver<Event>,
}

/// Ends a running command from another thread.
pub struct Stopper(SyncSender<Event>);

impl Stopper {
    /// Does what Ctrl+C does in a terminal: everything that the command started can still clean
    /// up, for half a second. The second time there is no waiting.
    pub fn stop(&self) {
        // Fails when the command has ended by itself.
        let _ = self.0.send(Event::Stop);
    }
}

impl Shell {
    pub fn new() -> Self {
        // The short queue makes a command that floods us wait, instead of filling the memory.
        let (sender, events) = sync_channel(16);
        Shell { sender, events }
    }

    pub fn stopper(&self) -> Stopper {
        Stopper(self.sender.clone())
    }

    /// Runs `command` with `sh` in `folder` and returns the payload of `shell_done`.
    ///
    /// The command ends when everything that it started has ended. After `timeout`, all of it is
    /// stopped and the code is 124. When a person stops it, the code is 130.
    pub fn run(self, command: &str, folder: &Path, timeout: Duration) -> Result<Value, OsError> {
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
        let mut deadline = Instant::now() + timeout;

        // What has to end: the shell, and the two streams, which can stay open for longer.
        let mut open = 1;
        if let Some(stream) = child.stdout.take() {
            forward(stream, Event::Stdout, self.sender.clone());
            open += 1;
        }
        if let Some(stream) = child.stderr.take() {
            forward(stream, Event::Stderr, self.sender.clone());
            open += 1;
        }
        let sender = self.sender;
        thread::spawn(move || sender.send(Event::Exited(child.wait().ok())));

        let (mut stdout, mut stderr, mut code) = (Vec::new(), Vec::new(), 1);
        let (mut stopped, mut timed_out) = (false, false);
        while open > 0 && !timed_out {
            match self.events.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
                Ok(Event::Stdout(bytes)) => stdout.extend(bytes),
                Ok(Event::Stderr(bytes)) => stderr.extend(bytes),
                Ok(Event::Closed) => open -= 1,
                Ok(Event::Exited(status)) => {
                    code = status.map_or(code, exit_code);
                    open -= 1;
                }
                Ok(Event::Stop) => {
                    let grace = if stopped { Duration::ZERO } else { GRACE };
                    deadline = deadline.min(Instant::now() + grace);
                    signal_group(group, "INT");
                    stopped = true;
                }
                Err(_) => timed_out = true,
            }
            // Something that never stops talking would always be faster than the clock.
            timed_out |= Instant::now() >= deadline && open > 0;
            stdout.truncate(MAX_OUTPUT_BYTES);
            stderr.truncate(MAX_OUTPUT_BYTES);
        }
        if stopped || timed_out {
            signal_group(group, "KILL");
        }
        if stopped {
            code = STOPPED;
        } else if timed_out {
            code = TIMED_OUT;
            if stderr.last().is_some_and(|last| *last != b'\n') {
                stderr.push(b'\n');
            }
            stderr.extend(format!("stopped after {} s", timeout.as_secs()).bytes());
        }
        Ok(json!({
            "command": command,
            "stdout": String::from_utf8_lossy(&stdout),
            "stderr": String::from_utf8_lossy(&stderr),
            "code": code,
            "stopped": stopped,
        }))
    }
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
                return;
            }
        }
        let _ = events.send(Event::Closed);
    });
}

/// A command that a signal stopped has no code of its own. Shells report 128 plus the signal.
fn exit_code(status: ExitStatus) -> i32 {
    status.code().unwrap_or_else(|| 128 + status.signal().unwrap_or(0))
}

/// Sends a signal to the shell and every program it started. The standard library can only stop one
/// process.
fn signal_group(group: u32, signal: &str) {
    let _ = Command::new("sh")
        .args(["-c", &format!("kill -s {signal} -- -{group}")])
        .stderr(Stdio::null())
        .status();
}

#[cfg(test)]
mod tests {
    use super::*;

    const LONG: Duration = Duration::from_secs(20);

    fn run(command: &str, folder: &Path, timeout: Duration) -> Result<Value, OsError> {
        Shell::new().run(command, folder, timeout)
    }

    /// Runs a command that writes to a named pipe for a long time, and stops it as soon as it has
    /// started. Returns the result once nothing that it started is left.
    fn run_and_stop(command: &str) -> Value {
        let folder = tempfile::tempdir().unwrap();
        run("mkfifo pipe", folder.path(), LONG).unwrap();
        let pipe = folder.path().join("pipe");
        let shell = Shell::new();
        let stopper = shell.stopper();
        let stopped = thread::spawn(move || {
            // Opening waits for the first process that writes, reading for the last one to end.
            let mut pipe = std::fs::File::open(pipe).unwrap();
            pipe.read_exact(&mut [0; 1]).unwrap();
            stopper.stop();
            pipe.read_to_end(&mut Vec::new()).unwrap();
        });
        let started = Instant::now();
        let result = shell.run(command, folder.path(), Duration::from_secs(60)).unwrap();
        stopped.join().unwrap();
        assert!(started.elapsed() < Duration::from_secs(30));
        result
    }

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
    fn a_stopped_command_ends_with_everything_it_started() {
        for command in [
            "echo started; (echo x; sleep 60) > pipe; echo never",
            "echo started; (echo x; sleep 60) > pipe & sleep 60; echo never",
            // It doesn't want to stop.
            "trap '' INT; echo started; (echo x; sleep 60; sleep 60) > pipe; echo never",
        ] {
            let result = run_and_stop(command);
            assert_eq!(result["stdout"], "started\n", "{command}");
            assert_eq!((&result["code"], &result["stopped"]), (&json!(STOPPED), &json!(true)));
        }
    }

    #[test]
    fn a_stopped_command_can_clean_up() {
        let result = run_and_stop("trap 'echo bye; exit 0' INT; (echo x; sleep 60) > pipe");
        assert_eq!((&result["stdout"], &result["code"]), (&json!("bye\n"), &json!(STOPPED)));
    }

    #[test]
    fn stopping_a_command_that_ended_does_nothing() {
        let folder = tempfile::tempdir().unwrap();
        let shell = Shell::new();
        let stopper = shell.stopper();
        assert_eq!(shell.run("true", folder.path(), LONG).unwrap()["stopped"], false);
        stopper.stop();
    }

    #[test]
    fn a_flood_of_output_is_cut() {
        let folder = tempfile::tempdir().unwrap();
        let result = run("yes | head -c 1000000", folder.path(), LONG).unwrap();
        assert_eq!(result["stdout"].as_str().unwrap().len(), MAX_OUTPUT_BYTES);
        assert_eq!(result["code"], 0);
    }
}
