//! How commands run on Windows: with the PowerShell that every Windows has, in a job. A terminal is a
//! pseudoconsole, the ConPTY.

use std::env;
use std::io::{self, Read, Write};
use std::os::windows::io::{AsRawHandle, RawHandle};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus};
use std::sync::{Arc, Mutex, PoisonError};

use portable_pty::{CommandBuilder, MasterPty, PtySize, native_pty_system};
use win32job::{ExtendedLimitInfo, Job};

use super::{Confinement, environment};

/// For the agent, which has to write its language.
pub const NAME: &str = "Windows PowerShell 5.1, which has no `&&` and no `||`";
/// All that a command gets of the OS's own environment. API keys and other secrets stay here.
pub const ENVIRONMENT: &[&str] = &[
    "PATH",
    "PATHEXT",
    "USERPROFILE",
    "HOMEDRIVE",
    "HOMEPATH",
    "USERNAME",
    "APPDATA",
    "LOCALAPPDATA",
    "TEMP",
    "TMP",
    "SystemRoot",
    "SystemDrive",
    "windir",
    "ComSpec",
    "ProgramData",
    "ProgramFiles",
    "ProgramFiles(x86)",
    "ProgramW6432",
    "PSModulePath",
    "PROCESSOR_ARCHITECTURE",
    "NUMBER_OF_PROCESSORS",
    "OS",
];
/// No black window appears for a command without a terminal.
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
/// Runs before the command. Without it the output has the old letters of the country, and `>` makes
/// files that only Windows can read.
const SETUP: &str = "[Console]::OutputEncoding = $OutputEncoding = New-Object Text.UTF8Encoding $false; \
     $PSDefaultParameterValues['*:Encoding'] = 'utf8'";
/// Runs after it. PowerShell itself doesn't pass on the code of a program.
const END: &str =
    "if ($?) { exit 0 } elseif ($LASTEXITCODE) { exit $LASTEXITCODE } else { exit 1 }";

/// Its full path, so that no other program with this name can take its place.
fn power_shell() -> PathBuf {
    let system = env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into());
    Path::new(&system).join(r"System32\WindowsPowerShell\v1.0\powershell.exe")
}

/// A command without a terminal. The caller connects its streams.
pub fn shell(command: &str) -> Command {
    let mut shell = Command::new(power_shell());
    // Progress would go into the errors.
    let script = format!("$ProgressPreference = 'SilentlyContinue'; {SETUP}\n{command}\n{END}");
    shell
        .args(["-NoLogo", "-NoProfile", "-NonInteractive", "-OutputFormat", "Text", "-Command"])
        .arg(script)
        .creation_flags(CREATE_NO_WINDOW);
    shell
}

pub fn exit_code(status: ExitStatus) -> i32 {
    status.code().unwrap_or(1)
}

/// The shell and every program it started. They end when the job is closed, also when SalmOS
/// crashes.
#[derive(Clone)]
pub struct Family(Arc<Mutex<Option<Job>>>);

impl Family {
    pub fn of(child: &Child, _: Option<&Confinement>) -> io::Result<Self> {
        Family::with(child.as_raw_handle())
    }

    fn with(process: RawHandle) -> io::Result<Self> {
        let mut limits = ExtendedLimitInfo::new();
        limits.limit_kill_on_job_close();
        let job = Job::create_with_limit_info(&limits).map_err(io::Error::other)?;
        job.assign_process(process as isize).map_err(io::Error::other)?;
        Ok(Family(Arc::new(Mutex::new(Some(job)))))
    }

    /// Windows has no way to ask a program without a terminal, so this is the end.
    pub fn interrupt(&self) {
        self.kill();
    }

    pub fn kill(&self) {
        drop(self.take());
    }

    /// The command has ended. What it left in the background goes on.
    pub fn let_go(&self) {
        if let Some(job) = self.take() {
            let _ = job.set_extended_limit_info(&ExtendedLimitInfo::new());
        }
    }

    fn take(&self) -> Option<Job> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).take()
    }
}

/// A command that runs in a pseudoconsole.
pub struct Terminal {
    pub family: Family,
    pub output: Box<dyn Read + Send>,
    pub keyboard: Box<dyn Write + Send>,
    pub size: Resizer,
    pub program: Program,
}

type Console = Arc<Mutex<Option<Box<dyn MasterPty + Send>>>>;

pub struct Resizer(Console);

impl Resizer {
    pub fn resize(&self, (cols, rows): (u16, u16)) {
        if let Some(console) = &*self.0.lock().unwrap_or_else(PoisonError::into_inner) {
            let _ = console.resize(size(cols, rows));
        }
    }
}

pub struct Program {
    child: Box<dyn portable_pty::Child + Send + Sync>,
    console: Console,
}

impl Program {
    /// Waits for its end and returns its code.
    pub fn wait(&mut self) -> Option<i32> {
        self.child.wait().ok().map(|status| status.exit_code().cast_signed())
    }
}

impl Drop for Program {
    /// The output of a pseudoconsole ends only when it is closed. That waits until somebody has read
    /// all of it, so it must not happen on the thread that reads.
    fn drop(&mut self) {
        let console = self.console.lock().unwrap_or_else(PoisonError::into_inner).take();
        drop(console);
    }
}

impl Terminal {
    /// There are never any `limits` on Windows.
    pub fn start(
        command: &str,
        folder: &Path,
        limits: Option<&Confinement>,
        (cols, rows): (u16, u16),
    ) -> io::Result<Self> {
        let pair = native_pty_system().openpty(size(cols, rows)).map_err(io::Error::other)?;
        let mut shell = CommandBuilder::new(power_shell());
        shell.args(["-NoLogo", "-NoProfile", "-Command", &format!("{SETUP}\n{command}\n{END}")]);
        shell.cwd(folder);
        shell.env_clear();
        environment(limits).for_each(|(name, value)| shell.env(name, value));
        let mut child = pair.slave.spawn_command(shell).map_err(io::Error::other)?;
        let (family, output, keyboard) =
            connect(&*child, &*pair.master).inspect_err(|_| drop(child.kill()))?;
        let console: Console = Arc::new(Mutex::new(Some(pair.master)));
        let size = Resizer(console.clone());
        Ok(Terminal { family, output, keyboard, size, program: Program { child, console } })
    }
}

type Connected = (Family, Box<dyn Read + Send>, Box<dyn Write + Send>);

fn connect(child: &dyn portable_pty::Child, console: &dyn MasterPty) -> io::Result<Connected> {
    let process = child.as_raw_handle().ok_or_else(|| io::Error::other("it ended at once"))?;
    let output = console.try_clone_reader().map_err(io::Error::other)?;
    let keyboard = console.take_writer().map_err(io::Error::other)?;
    Ok((Family::with(process)?, output, keyboard))
}

fn size(cols: u16, rows: u16) -> PtySize {
    PtySize { rows, cols, pixel_width: 0, pixel_height: 0 }
}

#[cfg(test)]
#[path = "windows_tests.rs"]
mod tests;
