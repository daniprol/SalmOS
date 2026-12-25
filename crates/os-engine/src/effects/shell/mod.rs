//! Runs one shell command to its end. It works on a background thread, and a [`Handle`] can stop it
//! from another one.
//!
//! - [`pipes`]: a command whose output is collected, for apps, agents and pipes.
//! - [`terminal`]: a command in a terminal of its own, which a person watches and types in.
//! - [`screen`]: what a terminal shows, worked out from the output of a program.
//! - [`keys`]: what a terminal sends to a program for each key.

mod keys;
mod pipes;
mod screen;
mod terminal;

use std::env;
use std::ffi::OsString;
use std::io::{self, Read};
use std::os::unix::process::ExitStatusExt;
use std::process::{Command, ExitStatus, Stdio};
use std::sync::mpsc::{Receiver, SyncSender, sync_channel};
use std::sync::{Arc, OnceLock};
use std::thread;
use std::time::Duration;

pub use keys::Typed;
pub use screen::Screen;

use super::confine::Confinement;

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
    /// One of the streams ended.
    Closed,
    Exited(Option<ExitStatus>),
    Stop,
    /// The person typed something for the program.
    Type(Typed),
}

/// A command that is about to run, and everything that happens to it.
pub struct Shell {
    sender: SyncSender<Event>,
    events: Receiver<Event>,
    group: Arc<OnceLock<u32>>,
}

/// A running command, for other threads.
#[derive(Clone)]
pub struct Handle {
    sender: SyncSender<Event>,
    /// The process group of the shell and everything that it started. Empty before the start.
    group: Arc<OnceLock<u32>>,
}

impl Handle {
    /// Does what Ctrl+C does in a terminal: everything that the command started can still clean
    /// up, for half a second. The second time there is no waiting.
    pub fn stop(&self) {
        // Fails when the command has ended by itself.
        let _ = self.sender.send(Event::Stop);
    }

    pub fn type_keys(&self, typed: Typed) {
        let _ = self.sender.send(Event::Type(typed));
    }

    /// Ends the command at once, because SalmOS ends.
    pub fn kill(&self) {
        if let Some(group) = self.group.get() {
            signal_group(*group, "KILL");
        }
    }
}

impl Shell {
    pub fn new() -> Self {
        // The short queue makes a command that floods us wait, instead of filling the memory.
        let (sender, events) = sync_channel(16);
        Shell { sender, events, group: Arc::default() }
    }

    pub fn handle(&self) -> Handle {
        Handle { sender: self.sender.clone(), group: self.group.clone() }
    }

    /// The first process of a group has the number of the group.
    fn started(&self, group: u32) -> u32 {
        *self.group.get_or_init(|| group)
    }
}

/// A confined command has some variables of its own.
fn environment(limits: Option<&Confinement>) -> Vec<(&'static str, OsString)> {
    let ours = ENVIRONMENT.into_iter().filter_map(|name| Some((name, env::var_os(name)?)));
    let own = limits.into_iter().flat_map(Confinement::environment);
    ours.chain(own.map(|(name, value)| (name, value.into()))).collect()
}

/// Starts a program with these limits, or without any.
fn start<T: Send>(
    limits: Option<&Confinement>,
    start: impl FnOnce() -> io::Result<T> + Send,
) -> io::Result<T> {
    match limits {
        Some(limits) => limits.start(start),
        None => start(),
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

/// How it ended counts more than the code that the shell gave.
fn outcome_code(code: i32, stopped: bool, timed_out: bool) -> i32 {
    match (stopped, timed_out) {
        (true, _) => STOPPED,
        (_, true) => TIMED_OUT,
        _ => code,
    }
}
