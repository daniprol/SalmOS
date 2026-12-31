//! A command without a terminal: its output is collected, and it gets no input.

use std::path::Path;
use std::process::Stdio;
use std::thread;
use std::time::{Duration, Instant};

use os_core::OsError;
use serde_json::{Value, json};

use super::system::{self, Family, exit_code};
use super::{Confinement, Event, GRACE, Shell, environment, forward, outcome_code};
use crate::effects::confine;

/// More output than this per stream is cut out of its middle, because the end of a long output often
/// says what went wrong.
const MAX_OUTPUT_BYTES: usize = 256 * 1024;
const CUT: &str = "\n... (cut) ...\n";

impl Shell {
    /// Runs `command` with the shell in `folder` and returns the payload of `shell_done`.
    ///
    /// The command ends when everything that it started has ended. After `timeout`, all of it is
    /// stopped and the code is 124. When a person stops it, the code is 130.
    pub fn run(
        self,
        command: &str,
        folder: &Path,
        limits: Option<&Confinement>,
        timeout: Duration,
    ) -> Result<Value, OsError> {
        let failed = |error| OsError::Invalid(format!("can't start a shell: {error}"));
        let mut shell = system::shell(command);
        shell
            .current_dir(folder)
            .env_clear()
            .envs(environment(limits))
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut child = confine::start(limits, || shell.spawn()).map_err(failed)?;
        let family = match Family::of(&child, limits) {
            Ok(family) => self.started(family),
            Err(error) => {
                // Nobody could stop it later.
                let _ = child.kill();
                let _ = child.wait();
                return Err(failed(error));
            }
        };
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
        thread::spawn(move || sender.send(Event::Exited(child.wait().ok().map(exit_code))));

        let (mut stdout, mut stderr, mut code) = (Output::default(), Output::default(), 1);
        let (mut stopped, mut timed_out) = (false, false);
        while open > 0 && !timed_out {
            match self.events.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
                Ok(Event::Stdout(bytes)) => stdout.add(bytes),
                Ok(Event::Stderr(bytes)) => stderr.add(bytes),
                Ok(Event::Closed) => open -= 1,
                Ok(Event::Exited(status)) => {
                    code = status.unwrap_or(code);
                    open -= 1;
                }
                Ok(Event::Stop) => {
                    let grace = if stopped { Duration::ZERO } else { GRACE };
                    deadline = deadline.min(Instant::now() + grace);
                    family.interrupt();
                    stopped = true;
                }
                // Nothing reads them.
                Ok(Event::Type(_)) => {}
                Err(_) => timed_out = true,
            }
            // Something that never stops talking would always be faster than the clock.
            timed_out |= Instant::now() >= deadline && open > 0;
        }
        if stopped || timed_out {
            family.kill();
        } else {
            family.let_go();
        }
        let mut stderr = stderr.text();
        if timed_out && !stopped {
            if !stderr.is_empty() && !stderr.ends_with('\n') {
                stderr.push('\n');
            }
            stderr += &format!("stopped after {} s", timeout.as_secs());
        }
        Ok(json!({
            "command": command,
            "stdout": stdout.text(),
            "stderr": stderr,
            "code": outcome_code(code, stopped, timed_out),
            "stopped": stopped,
        }))
    }
}

/// One stream, without the middle when it is too long.
#[derive(Default)]
struct Output {
    bytes: Vec<u8>,
    is_cut: bool,
}

impl Output {
    fn add(&mut self, bytes: Vec<u8>) {
        self.bytes.extend(bytes);
        let too_many = self.bytes.len().saturating_sub(MAX_OUTPUT_BYTES);
        if too_many > 0 {
            let start = MAX_OUTPUT_BYTES / 2;
            self.bytes.drain(start..start + too_many);
            self.is_cut = true;
        }
    }

    fn text(&self) -> String {
        let text = |bytes| {
            let text = String::from_utf8_lossy(bytes).into_owned();
            // So that apps and agents get the same everywhere.
            if cfg!(windows) { text.replace("\r\n", "\n") } else { text }
        };
        if !self.is_cut {
            return text(&self.bytes);
        }
        let (start, end) = self.bytes.split_at(MAX_OUTPUT_BYTES / 2);
        text(start) + CUT + &text(end)
    }
}

#[cfg(all(test, unix))]
mod tests {
    use std::env;
    use std::io::Read;

    use super::super::ENVIRONMENT;
    use super::*;

    use super::super::{STOPPED, TIMED_OUT};

    const LONG: Duration = Duration::from_secs(20);

    fn run(command: &str, folder: &Path, timeout: Duration) -> Result<Value, OsError> {
        Shell::new().run(command, folder, None, timeout)
    }

    /// Runs a command that writes to a named pipe for a long time, and stops it as soon as it has
    /// started. Returns the result once nothing that it started is left.
    fn run_and_stop(command: &str) -> Value {
        let folder = tempfile::tempdir().unwrap();
        run("mkfifo pipe", folder.path(), LONG).unwrap();
        let pipe = folder.path().join("pipe");
        let shell = Shell::new();
        let stopper = shell.handle();
        let stopped = thread::spawn(move || {
            // Opening waits for the first process that writes, reading for the last one to end.
            let mut pipe = std::fs::File::open(pipe).unwrap();
            pipe.read_exact(&mut [0; 1]).unwrap();
            stopper.stop();
            pipe.read_to_end(&mut Vec::new()).unwrap();
        });
        let started = Instant::now();
        let result = shell.run(command, folder.path(), None, Duration::from_secs(60)).unwrap();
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
        let stopper = shell.handle();
        assert_eq!(shell.run("true", folder.path(), None, LONG).unwrap()["stopped"], false);
        stopper.stop();
    }

    #[test]
    fn a_flood_of_output_is_cut() {
        let folder = tempfile::tempdir().unwrap();
        let result = run("yes | head -c 1000000", folder.path(), LONG).unwrap();
        assert_eq!(result["stdout"].as_str().unwrap().len(), MAX_OUTPUT_BYTES + CUT.len());
        let result =
            run("echo first; yes | head -c 1000000; echo last", folder.path(), LONG).unwrap();
        let output = result["stdout"].as_str().unwrap().to_string();
        assert!(output.starts_with("first") && output.ends_with("last\n"));
        assert_eq!(result["code"], 0);
    }
}
