//! A command in a terminal of its own, a PTY. The program believes that a person sits in front of it:
//! it uses colors, shows progress, asks questions, and can take the whole screen.

use std::io::Write;
use std::path::Path;
use std::sync::mpsc::{Sender, channel};
use std::thread;
use std::time::{Duration, Instant};

use os_core::OsError;
use serde_json::{Value, json};

use super::screen::Emulator;
use super::system::Terminal;
use super::{Confinement, Event, GRACE, Screen, Shell, forward, outcome_code};

/// How often the screen is shown while a program writes.
const FRAME: Duration = Duration::from_millis(50);
/// How long to wait for more letters before the first frame, so that a line comes as a whole.
const LETTERS: Duration = Duration::from_millis(5);
/// A program that says nothing for this long, such as `cat`, waits for the person. The first frame tells
/// the OS that the keys are for it now.
const SILENCE: Duration = Duration::from_millis(300);
/// How long the last output may take to arrive after the shell has ended. Only a program that goes on
/// in the background makes us wait.
const LAST_OUTPUT: Duration = Duration::from_secs(1);
const CTRL_C: u8 = 3;
impl Shell {
    /// Runs `command` with the shell in `folder`, in a terminal with `cols` columns and `rows` rows. Calls
    /// `show` whenever there is something new to see, and returns the payload of `shell_done`.
    ///
    /// After `limit`, or when a person stops it, everything that the command started is stopped.
    pub fn run_in_terminal(
        self,
        command: &str,
        folder: &Path,
        limits: Option<&Confinement>,
        (cols, rows): (u16, u16),
        limit: Duration,
        show: impl Fn(Screen),
    ) -> Result<Value, OsError> {
        let failed = |error| OsError::Invalid(format!("can't start a terminal: {error}"));
        let terminal = Terminal::start(command, folder, limits, (cols, rows)).map_err(failed)?;
        let family = self.started(terminal.family);
        let (started, mut size) = (Instant::now(), (cols, rows));

        let keyboard = keyboard(terminal.keyboard);
        forward(terminal.output, Event::Stdout, self.sender.clone());
        let (sender, mut program) = (self.sender, terminal.program);
        thread::spawn(move || {
            let _ = sender.send(Event::Exited(program.wait()));
        });

        let mut emulator = Emulator::new(cols, rows);
        let mut deadline = started + limit;
        let (mut next_frame, mut last_frame) = (Some(started + SILENCE), started);
        let (mut code, mut has_exited, mut talked) = (1, false, false);
        let (mut stopped, mut open, mut is_reading) = (false, true, true);
        while open {
            let until = next_frame.map_or(deadline, |frame| deadline.min(frame));
            match self.events.recv_timeout(until.saturating_duration_since(Instant::now())) {
                Ok(Event::Stdout(bytes) | Event::Stderr(bytes)) => {
                    let answers = emulator.read(&bytes);
                    if !answers.is_empty() {
                        let _ = keyboard.send(answers);
                    }
                    let soon = (last_frame + FRAME).max(Instant::now() + LETTERS);
                    next_frame = Some(next_frame.map_or(soon, |frame| soon.min(frame)));
                }
                Ok(Event::Closed) => is_reading = false,
                Ok(Event::Exited(status)) => {
                    code = status.unwrap_or(code);
                    has_exited = true;
                    deadline = deadline.min(Instant::now() + LAST_OUTPUT);
                }
                Ok(Event::Stop) => {
                    let grace = if stopped { Duration::ZERO } else { GRACE };
                    deadline = deadline.min(Instant::now() + grace);
                    if cfg!(windows) {
                        // This key is the only way to ask a program there.
                        let _ = keyboard.send(vec![CTRL_C]);
                    } else {
                        family.interrupt();
                    }
                    stopped = true;
                }
                Ok(Event::Type(typed)) => {
                    talked |= !typed.is_only_size();
                    if let Some(new) = typed.size.filter(|new| *new != size) {
                        size = new;
                        emulator.resize(new.0, new.1);
                        terminal.size.resize(new);
                    }
                    let (application_keys, marks_paste) = emulator.switches();
                    let _ = keyboard.send(typed.bytes(application_keys, marks_paste));
                }
                // It is time for a frame, or for the end.
                Err(_) => {}
            }
            let now = Instant::now();
            open = (is_reading || !has_exited) && now < deadline;
            if open && next_frame.is_some_and(|frame| now >= frame) {
                (next_frame, last_frame) = (None, now);
                show(emulator.screen(false));
            }
        }
        let timed_out = !has_exited && !stopped;
        if stopped || timed_out {
            family.kill();
        } else {
            family.let_go();
        }
        let mut result = json!({
            "command": command,
            "lines": emulator.screen(true).lines,
            "code": outcome_code(code, stopped, timed_out),
            "stopped": stopped,
        });
        if !talked {
            result["seconds"] = started.elapsed().as_secs().into();
        }
        Ok(result)
    }
}

/// Writes what the person types, on a thread of its own. A program that doesn't read would make us
/// wait otherwise.
fn keyboard(mut program: impl Write + Send + 'static) -> Sender<Vec<u8>> {
    let (sender, typed) = channel::<Vec<u8>>();
    thread::spawn(move || {
        for bytes in typed {
            if program.write_all(&bytes).and_then(|()| program.flush()).is_err() {
                return;
            }
        }
    });
    sender
}

#[cfg(all(test, unix))]
mod tests;
