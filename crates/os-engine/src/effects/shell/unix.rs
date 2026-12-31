//! How commands run on Linux and macOS: with `sh`, in a process group of their own.

use std::io::{self, Read, Write};
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::path::Path;
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::Arc;

use pty_process::Size;
use pty_process::blocking::{Command as TerminalCommand, Pty, open};

use super::{Confinement, environment};
use crate::effects::confine;

/// For the agent, which has to write its language.
pub const NAME: &str = "sh";
/// All that a command gets of the OS's own environment. API keys and other secrets stay here.
pub const ENVIRONMENT: &[&str] = &["PATH", "HOME", "LANG", "TERM", "USER", "TMPDIR"];
/// Programs look here for what the terminal can do.
const KIND: [(&str, &str); 2] = [("TERM", "xterm-256color"), ("CLICOLOR", "1")];
/// Runs before the command. On Linux a shell gets colors in lists only this way, on a Mac `CLICOLOR` is
/// enough.
const SETUP: &str = if cfg!(target_os = "linux") { "alias ls='ls --color=auto'\n" } else { "" };

/// A command without a terminal. The caller connects its streams.
pub fn shell(command: &str) -> Command {
    let mut shell = Command::new("sh");
    shell.args(["-c", command]).process_group(0);
    shell
}

/// The code of a finished command. One that a signal stopped has none. Shells report 128 plus the
/// signal.
pub fn exit_code(status: ExitStatus) -> i32 {
    status.code().unwrap_or_else(|| 128 + status.signal().unwrap_or(0))
}

/// The shell and every program it started: a process group, which has the number of its first
/// process. The standard library can only stop one process.
#[derive(Clone)]
pub struct Family {
    group: u32,
    /// Those of a confined command, also in other groups.
    confined: Option<confine::Family>,
}

impl Family {
    pub fn of(child: &Child, limits: Option<&Confinement>) -> io::Result<Self> {
        Ok(Family { group: child.id(), confined: limits.map(Confinement::family) })
    }

    /// Lets the programs clean up behind themselves.
    pub fn interrupt(&self) {
        self.signal("INT");
    }

    pub fn kill(&self) {
        self.signal("KILL");
        self.let_go();
    }

    /// The command has ended. What it left in the background goes on, unless it is confined: it could wait for SalmOS to
    /// open a file, and put a link in its way.
    pub fn let_go(&self) {
        if let Some(confined) = &self.confined {
            confined.end(self.group);
        }
    }

    fn signal(&self, signal: &str) {
        let group = self.group;
        let _ = Command::new("sh")
            .args(["-c", &format!("kill -s {signal} -- -{group}")])
            .stderr(Stdio::null())
            .status();
    }
}

/// A command that runs in a PTY.
pub struct Terminal {
    pub family: Family,
    pub output: End,
    pub keyboard: End,
    pub size: Resizer,
    pub program: Program,
}

/// One end of the PTY, for the thread that reads and for the one that writes.
pub struct End(Arc<Pty>);

impl Read for End {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        (&*self.0).read(buffer)
    }
}

impl Write for End {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        (&*self.0).write(bytes)
    }

    fn flush(&mut self) -> io::Result<()> {
        (&*self.0).flush()
    }
}

pub struct Resizer(Arc<Pty>);

impl Resizer {
    pub fn resize(&self, (cols, rows): (u16, u16)) {
        let _ = self.0.resize(Size::new(rows, cols));
    }
}

pub struct Program(Child);

impl Program {
    /// Waits for its end and returns its code.
    pub fn wait(&mut self) -> Option<i32> {
        self.0.wait().ok().map(exit_code)
    }
}

impl Terminal {
    pub fn start(
        command: &str,
        folder: &Path,
        limits: Option<&Confinement>,
        (cols, rows): (u16, u16),
    ) -> io::Result<Self> {
        let (pty, program_end) = open().map_err(io::Error::other)?;
        pty.resize(Size::new(rows, cols)).map_err(io::Error::other)?;
        let shell = TerminalCommand::new("sh")
            .args(["-c", &format!("{SETUP}{command}")])
            .current_dir(folder)
            .env_clear()
            .envs(environment(limits))
            .envs(KIND);
        let spawn = || shell.spawn(program_end).map_err(io::Error::other);
        let child = confine::start(limits, spawn)?;
        let pty = Arc::new(pty);
        Ok(Terminal {
            family: Family::of(&child, limits)?,
            output: End(pty.clone()),
            keyboard: End(pty.clone()),
            size: Resizer(pty),
            program: Program(child),
        })
    }
}
