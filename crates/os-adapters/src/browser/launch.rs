//! Finds a Chromium on this computer and starts it without a window.

use std::env;
use std::fmt::Display;
use std::fs::{self, File};
use std::path::{Path, PathBuf};
#[cfg(unix)]
use std::process::Command;
use std::process::{Child, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use os_core::{OsError, tr, tr_with};
use tempfile::TempDir;

#[cfg(windows)]
use super::bridge::{ENVIRONMENT, command, installed};
use super::pipe::Pipe;

/// Programs with the same engine, in the order in which they are tried.
/// The first one is made for programs like this one and needs half the memory. The last one is the
/// same from Google, but nothing keeps it up to date.
const NAMES: [&str; 10] = [
    "chromium-headless-shell",
    "chromium",
    "chromium-browser",
    "google-chrome",
    "google-chrome-stable",
    "chrome",
    "brave-browser",
    "microsoft-edge",
    "microsoft-edge-stable",
    "chrome-headless-shell",
];
/// Where the systems and the browsers themselves put these programs.
#[cfg(unix)]
const FOLDERS: [&str; 6] = [
    "/usr/local/bin",
    "/usr/bin",
    "/opt/google/chrome",
    "/opt/brave.com/brave",
    "/opt/microsoft/msedge",
    "/snap/bin",
];
#[cfg(windows)]
const FOLDERS: [&str; 0] = [];
#[cfg(unix)]
const FLATPAKS: [&str; 4] =
    ["org.chromium.Chromium", "com.google.Chrome", "com.brave.Browser", "com.microsoft.Edge"];
#[cfg(unix)]
const MAC_APPS: [&str; 4] = ["Chromium", "Google Chrome", "Brave Browser", "Microsoft Edge"];

/// How long Chromium may take to end.
const GOODBYE: Duration = Duration::from_secs(2);

/// All that Chromium gets of our environment. API keys and other secrets stay here.
#[cfg(unix)]
const ENVIRONMENT: &[&str] = &[
    "PATH",
    "HOME",
    "LANG",
    "USER",
    "TMPDIR",
    "XDG_RUNTIME_DIR",
    // Ubuntu's Chromium is a snap, which asks the system for a place to run.
    "DBUS_SESSION_BUS_ADDRESS",
    "http_proxy",
    "https_proxy",
    "no_proxy",
    "HTTP_PROXY",
    "HTTPS_PROXY",
    "NO_PROXY",
];

const FLAGS: [&str; 12] = [
    "--headless",
    "--remote-debugging-pipe",
    "--no-first-run",
    "--no-default-browser-check",
    "--disable-extensions",
    "--disable-sync",
    "--disable-background-networking",
    "--disable-component-update",
    "--disable-back-forward-cache",
    "--disable-smooth-scrolling",
    "--mute-audio",
    "--enable-features=WebMCP",
];

/// Chromium listens on file 3 and answers on file 4. A pipe is safer than a port, which every
/// program on this computer could use. The shell moves our two pipes there.
#[cfg(unix)]
const START: &str = r#"exec "$0" "$@" 3<&0 4>&1 </dev/null >/dev/null"#;

/// A Chromium that is running. When this is dropped, it has ended and its profile is deleted. The
/// pipe has to be dropped first.
pub struct Process {
    child: Child,
    profile: TempDir,
}

/// The start of the name of each profile's folder. It is in the command of Chromium, which tells it
/// apart from other programs.
pub const PROFILE: &str = "salmos-browser-";

/// The programs that may work, best first. A `program` that the person chose is the only one.
pub fn find(program: Option<&Path>) -> Vec<PathBuf> {
    if let Some(program) = program {
        return vec![program.into()];
    }
    let mut folders: Vec<PathBuf> =
        env::var_os("PATH").iter().flat_map(|path| env::split_paths(path)).collect();
    // A program that was started from a menu can have a short `PATH`.
    folders.extend(FOLDERS.map(PathBuf::from));
    let named = NAMES.iter().flat_map(|name| folders.iter().map(move |it| it.join(name)));
    let mut found: Vec<PathBuf> = Vec::new();
    for path in named.chain(installed()).filter(|path| path.is_file()) {
        // The same program can have many names.
        let is_known = |it: &PathBuf| fs::canonicalize(it).ok() == fs::canonicalize(&path).ok();
        if !found.iter().any(is_known) || path.starts_with("/snap") {
            found.push(path);
        }
    }
    found
}

/// Chromium streams pictures of its pages in this scale, whatever the scale of a page is. It can't be
/// changed later.
pub fn scale(percent: u16) -> String {
    format!("--force-device-scale-factor={}", f32::from(percent) / 100.0)
}

#[cfg(unix)]
fn installed() -> impl Iterator<Item = PathBuf> {
    let apps =
        MAC_APPS.iter().map(|app| format!("/Applications/{app}.app/Contents/MacOS/{app}").into());
    let home = env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/share/flatpak"));
    let flatpak = [Some("/var/lib/flatpak".into()), home].into_iter().flatten();
    let flatpaks = flatpak
        .flat_map(|it: PathBuf| FLATPAKS.iter().map(move |app| it.join("exports/bin").join(app)));
    apps.chain(flatpaks)
}

/// The start of a command for `program`. The caller adds the flags.
#[cfg(unix)]
fn command(program: &Path) -> std::io::Result<Command> {
    let mut command = Command::new("sh");
    command.args(["-c", START]).arg(program);
    Ok(command)
}

/// `more` are flags for this one alone.
pub fn start(program: &Path, more: &[&str]) -> Result<(Process, Pipe), OsError> {
    let failed = |error| {
        let values: [(&str, &dyn Display); 2] =
            [("program", &program.display()), ("reason", &error)];
        OsError::Web(tr_with("can't start {program}: {reason}", &values))
    };
    let profile = tempfile::Builder::new().prefix(PROFILE).tempdir().map_err(failed)?;
    let log = File::create(profile.path().join("log")).map_err(failed)?;
    let mut child = command(program)
        .map_err(failed)?
        .args(FLAGS)
        .args(more)
        .arg(format!("--user-data-dir={}", profile.path().join("profile").display()))
        .arg("--no-startup-window")
        .env_clear()
        .envs(ENVIRONMENT.iter().filter_map(|name| Some((name, env::var_os(name)?))))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(log)
        .spawn()
        .map_err(failed)?;
    let (Some(input), Some(output)) = (child.stdin.take(), child.stdout.take()) else {
        return Err(OsError::Web(tr("can't talk to Chromium").into()));
    };
    Ok((Process { child, profile }, Pipe::new(input, output)))
}

impl Process {
    /// The last thing that Chromium wrote before it ended.
    pub fn last_words(&self) -> String {
        let log = fs::read(self.profile.path().join("log")).unwrap_or_default();
        let log = String::from_utf8_lossy(&log);
        let line =
            log.lines().rfind(|line| !line.trim().is_empty()).unwrap_or(tr("it said nothing"));
        // Without the time and the place in the code of Chromium.
        line.rsplit_once("] ").map_or(line, |(_, words)| words).into()
    }
}

impl Drop for Process {
    /// Chromium ends by itself when the pipe is closed, which takes a tenth of a second. Only then
    /// can the profile go: a killed Chromium leaves programs behind that still write to it.
    fn drop(&mut self) {
        let start = Instant::now();
        while start.elapsed() < GOODBYE {
            if !matches!(self.child.try_wait(), Ok(None)) {
                return;
            }
            thread::sleep(Duration::from_millis(10));
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
