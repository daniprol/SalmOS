//! Starts a server that is a program on this computer. It has all rights of the person, so SalmOS starts one only after
//! their yes, and gives it nothing that it has no use for.

use std::env;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use os_core::{OsError, tr, tr_with};
use rmcp::transport::child_process::TokioChildProcess;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::{ChildStderr, Command};
use tokio::sync::watch;
use tokio::time::timeout;

use super::command_line::is_runner;
use crate::lock::lock;

/// The variables of SalmOS that a program gets. All others stay here, because keys can be among them.
const VARIABLES: [&str; 42] = [
    "HOME",
    "USER",
    "LOGNAME",
    "SHELL",
    "LANG",
    "LANGUAGE",
    "TERM",
    "TZ",
    "TMPDIR",
    "DISPLAY",
    "WAYLAND_DISPLAY",
    "XAUTHORITY",
    "DBUS_SESSION_BUS_ADDRESS",
    "NVM_DIR",
    "VOLTA_HOME",
    "PNPM_HOME",
    "JAVA_HOME",
    "DOCKER_HOST",
    // The way to the network.
    "HTTP_PROXY",
    "HTTPS_PROXY",
    "NO_PROXY",
    "http_proxy",
    "https_proxy",
    "no_proxy",
    "SSL_CERT_FILE",
    "SSL_CERT_DIR",
    "NODE_EXTRA_CA_CERTS",
    // Windows.
    "SystemRoot",
    "SystemDrive",
    "ComSpec",
    "PATHEXT",
    "TEMP",
    "TMP",
    "USERPROFILE",
    "APPDATA",
    "LOCALAPPDATA",
    "ProgramData",
    "ProgramFiles",
    "ProgramFiles(x86)",
    "HOMEDRIVE",
    "HOMEPATH",
    "PROCESSOR_ARCHITECTURE",
];
/// Where people install programs. A desktop that was not started from a terminal often doesn't know these.
const PLACES: [&str; 3] = ["/opt/homebrew/bin", "/usr/local/bin", "/snap/bin"];
const PLACES_AT_HOME: [&str; 5] =
    [".local/bin", ".cargo/bin", ".bun/bin", ".volta/bin", ".deno/bin"];
/// What stands before a folder with code.
const CODE_FLAGS: [&str; 10] = [
    "--directory",
    "--project",
    "--prefix",
    "--cwd",
    "--from",
    "--with",
    "--with-editable",
    "--package",
    "-C",
    "-p",
];
/// What `uv`, `pnpm` and others have before the name of the program.
const JOBS: [&str; 6] = ["run", "tool", "x", "exec", "dlx", "start"];
/// What is kept of the words that a program says about itself.
const MAX_WORDS: usize = 600;

/// How long to wait for the rest of its words. Another program that it started can hold on to them for ever.
const LAST_WORDS: Duration = Duration::from_secs(1);

/// What a program said about itself last, for the person when it fails.
#[derive(Clone)]
pub struct LastWords {
    text: Arc<Mutex<String>>,
    /// Closed as soon as the program can say no more.
    is_speaking: watch::Receiver<()>,
}

impl LastWords {
    /// Waits for what an ended program said. Its end can be known here before its words are.
    pub async fn all(&self) -> &LastWords {
        let mut is_speaking = self.is_speaking.clone();
        let _ = timeout(LAST_WORDS, is_speaking.changed()).await;
        self
    }
}

/// Everything about a program, with its secrets.
pub struct Program {
    pub command: String,
    pub arguments: Vec<String>,
    pub variables: Vec<(String, String)>,
}

pub fn start(
    program: &Program,
    workspace: &Path,
) -> Result<(TokioChildProcess, LastWords), OsError> {
    let home = home();
    check(program, &home, workspace)?;
    let path = search_path(&home);
    let missing = || {
        OsError::Web(tr_with(
            "the program `{program}` was not found on this computer. Install it first",
            &[("program", &program.command)],
        ))
    };
    // Also finds `npx.cmd` on Windows.
    let found = which::which_in(&program.command, Some(&path), &home).map_err(|_| missing())?;
    let mut command = Command::new(found);
    // An agent can write into the workspace, and some programs run what they find in their folder.
    command.args(&program.arguments).current_dir(&home).env_clear();
    command.envs(VARIABLES.iter().filter_map(|name| Some((name, env::var_os(name)?))));
    command.env("PATH", &path).envs(program.variables.iter().cloned());
    let starting = TokioChildProcess::builder(command).stderr(std::process::Stdio::piped()).spawn();
    let (process, errors) = starting.map_err(|error| {
        OsError::Web(tr_with(
            "`{program}` doesn't start: {error}",
            &[("program", &program.command), ("error", &error)],
        ))
    })?;
    let (speaking, is_speaking) = watch::channel(());
    let words = LastWords { text: Arc::default(), is_speaking };
    if let Some(errors) = errors {
        tokio::spawn(listen(errors, words.text.clone(), speaking));
    }
    Ok((process, words))
}

/// Reads all that a program says, because it would wait otherwise, and keeps the end.
async fn listen(errors: ChildStderr, words: Arc<Mutex<String>>, _speaking: watch::Sender<()>) {
    let mut lines = BufReader::new(errors).lines();
    while let Ok(Some(line)) = lines.next_line().await {
        let mut words = lock(&words);
        words.push_str(line.trim_end());
        words.push('\n');
        let more = words.chars().count().saturating_sub(MAX_WORDS);
        let cut = words.char_indices().nth(more).map_or(0, |(place, _)| place);
        words.drain(..cut);
    }
}

/// An agent can change the files in the workspace, and what it writes there is confined. A server is not, so it must not
/// be one of those files, or come from a folder there. A folder that a server is about is fine.
fn check(program: &Program, home: &Path, workspace: &Path) -> Result<(), OsError> {
    let Ok(workspace) = workspace.canonicalize() else { return Ok(()) };
    let is_runner = is_runner(&program.command);
    // `node folder` runs what is in the folder, and so does `uv --directory folder run server`.
    let is_target = |word: &&String| !word.starts_with('-') && !JOBS.contains(&word.as_str());
    let target = program.arguments.iter().find(is_target).filter(|_| is_runner);
    let mut before = "";
    let mut words = vec![(program.command.as_str(), false)];
    for word in &program.arguments {
        let name = word.split_once('=').map_or(before, |(name, _)| name);
        let value = word.rsplit_once('=').map_or(word.as_str(), |(_, value)| value);
        words.push((value, CODE_FLAGS.contains(&name) || target == Some(word)));
        before = word;
    }
    for (name, value) in &program.variables {
        // Such as `PYTHONPATH`, and `NODE_OPTIONS=--require file.js`.
        let is_code = name.ends_with("PATH") || name.ends_with("OPTIONS");
        words.extend(value.split([':', ';', ' ', '=']).map(|word| (word, is_code)));
    }
    for (word, is_code) in words.into_iter().filter(|(word, _)| !word.is_empty()) {
        let Ok(file) = home.join(word).canonicalize() else { continue };
        if (is_code || file.is_file()) && file.starts_with(&workspace) {
            return Err(OsError::Denied(tr_with(
                "`{file}` is in the SalmOS folder, where agents can change it. Move it somewhere else first",
                &[("file", &word)],
            )));
        }
    }
    Ok(())
}

fn home() -> PathBuf {
    let home = env::var_os("HOME").or_else(|| env::var_os("USERPROFILE"));
    home.map_or_else(env::temp_dir, PathBuf::from)
}

fn search_path(home: &Path) -> std::ffi::OsString {
    let own = env::var_os("PATH").unwrap_or_default();
    let mut places: Vec<PathBuf> = env::split_paths(&own).collect();
    if !cfg!(windows) {
        let more = PLACES.iter().map(PathBuf::from);
        for place in more.chain(PLACES_AT_HOME.iter().map(|place| home.join(place))) {
            if !places.contains(&place) {
                places.push(place);
            }
        }
    }
    env::join_paths(places).unwrap_or(own)
}

/// Why a program ended, in its own last words.
pub fn ended(words: &LastWords) -> String {
    let words = lock(&words.text).trim().to_string();
    if words.is_empty() {
        return tr("the program ended without a word").into();
    }
    tr_with("the program ended. It said: {words}", &[("words", &words)])
}
