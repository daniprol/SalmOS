//! Runs one shell command to its end. It works on a background thread, and a [`Handle`] can stop it
//! from another one.
//!
//! - [`pipes`]: a command whose output is collected, for apps, agents and pipes.
//! - [`terminal`]: a command in a terminal of its own, which a person watches and types in.
//! - [`screen`]: what a terminal shows, worked out from the output of a program.
//! - [`keys`]: what a terminal sends to a program for each key.
//! - `unix.rs` and `windows.rs`, both called [`system`]: the shell, stopping it, and its terminal.

mod keys;
mod pipes;
mod screen;
#[cfg_attr(unix, path = "unix.rs")]
#[cfg_attr(windows, path = "windows.rs")]
mod system;
mod terminal;

use std::env;
use std::ffi::OsString;
use std::io::Read;
use std::sync::mpsc::{Receiver, SyncSender, sync_channel};
use std::sync::{Arc, OnceLock};
use std::thread;
use std::time::Duration;

pub use keys::Typed;
pub use screen::Screen;
pub use system::NAME;
use system::{ENVIRONMENT, Family};

use super::confine::Confinement;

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
    /// The shell ended, with this code.
    Exited(Option<i32>),
    Stop,
    /// The person typed something for the program.
    Type(Typed),
}

/// A command that is about to run, and everything that happens to it.
pub struct Shell {
    sender: SyncSender<Event>,
    events: Receiver<Event>,
    family: Arc<OnceLock<Family>>,
}

/// A running command, for other threads.
#[derive(Clone)]
pub struct Handle {
    sender: SyncSender<Event>,
    /// The shell and everything that it started. Empty before the start.
    family: Arc<OnceLock<Family>>,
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
        if let Some(family) = self.family.get() {
            family.kill();
        }
    }
}

impl Shell {
    pub fn new() -> Self {
        // The short queue makes a command that floods us wait, instead of filling the memory.
        let (sender, events) = sync_channel(16);
        Shell { sender, events, family: Arc::default() }
    }

    pub fn handle(&self) -> Handle {
        Handle { sender: self.sender.clone(), family: self.family.clone() }
    }

    fn started(&self, family: Family) -> Family {
        self.family.get_or_init(|| family).clone()
    }
}

/// A confined command has some variables of its own.
pub fn environment(limits: Option<&Confinement>) -> impl Iterator<Item = (&'static str, OsString)> {
    let ours = ENVIRONMENT.iter().filter_map(|name| Some((*name, env::var_os(name)?)));
    let own = limits.into_iter().flat_map(Confinement::environment);
    ours.chain(own.map(|(name, value)| (name, value.into())))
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

/// How it ended counts more than the code that the shell gave.
fn outcome_code(code: i32, stopped: bool, timed_out: bool) -> i32 {
    match (stopped, timed_out) {
        (true, _) => STOPPED,
        (_, true) => TIMED_OUT,
        _ => code,
    }
}
