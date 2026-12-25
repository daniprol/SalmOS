//! Where the output of a command and the files that it writes are from: from this computer, or from
//! anywhere. An agent has no reason to fool this list, because once it has read the words of somebody
//! else it asks anyway.

use super::{READERS, is_option};
use crate::permissions::shell_line::Line;

/// Programs whose output is about files here, besides those that only read. Some are only local with
/// one of these first words.
const LOCAL: [(&str, &[&str]); 59] = [
    ("cargo", &["build", "check", "clippy", "doc", "fmt", "test"]),
    ("git", &GIT),
    ("go", &["build", "fmt", "test", "vet"]),
    ("npm", &SCRIPTS),
    ("pnpm", &SCRIPTS),
    ("yarn", &SCRIPTS),
    ("[", &[]),
    ("awk", &[]),
    ("black", &[]),
    ("chmod", &[]),
    ("clang", &[]),
    ("cmp", &[]),
    ("comm", &[]),
    ("cp", &[]),
    ("date", &[]),
    ("df", &[]),
    ("eslint", &[]),
    ("expr", &[]),
    ("false", &[]),
    ("file", &[]),
    ("free", &[]),
    ("gcc", &[]),
    ("hostname", &[]),
    ("id", &[]),
    ("javac", &[]),
    ("jest", &[]),
    ("jq", &[]),
    ("ln", &[]),
    ("make", &[]),
    ("mkdir", &[]),
    ("mv", &[]),
    ("mypy", &[]),
    ("nl", &[]),
    ("paste", &[]),
    ("prettier", &[]),
    ("printenv", &[]),
    ("printf", &[]),
    ("ps", &[]),
    ("pytest", &[]),
    ("realpath", &[]),
    ("rg", &[]),
    ("rm", &[]),
    ("ruff", &[]),
    ("rustc", &[]),
    ("sed", &[]),
    ("seq", &[]),
    ("sleep", &[]),
    ("stat", &[]),
    ("tee", &[]),
    ("test", &[]),
    ("touch", &[]),
    ("true", &[]),
    ("tsc", &[]),
    ("uname", &[]),
    ("unittest", &[]),
    ("uptime", &[]),
    ("vitest", &[]),
    ("which", &[]),
    ("yes", &[]),
];
const SCRIPTS: [&str; 2] = ["run", "test"];
const GIT: [&str; 21] = [
    "add",
    "blame",
    "branch",
    "checkout",
    "commit",
    "config",
    "describe",
    "diff",
    "grep",
    "init",
    "log",
    "ls-files",
    "mv",
    "restore",
    "rev-parse",
    "rm",
    "show",
    "stash",
    "status",
    "switch",
    "tag",
];
/// What `git` says without looking into the files.
const GIT_NAMES: [&str; 9] =
    ["add", "branch", "commit", "config", "init", "ls-files", "mv", "rm", "status"];

/// Programs that say something about files, but not what is in them.
const NAMES_ONLY: [&str; 17] = [
    "basename", "chmod", "cp", "dirname", "du", "echo", "find", "ln", "ls", "mkdir", "mv", "pwd",
    "rm", "stat", "touch", "tree", "wc",
];

/// These start the program that comes after them.
const STARTERS: [&[&str]; 9] = [
    &["npx"],
    &["pnpm", "exec"],
    &["poetry", "run"],
    &["python", "-m"],
    &["python3", "-m"],
    &["time"],
    &["uv", "run"],
    &["xargs"],
    &["yarn", "exec"],
];

/// These run a program that is in the file after them.
const RUNNERS: [&str; 9] =
    ["bash", "bun", "deno", "node", "perl", "python", "python3", "ruby", "sh"];

/// Programs that get packages from the network, and what they need for that.
const INSTALLERS: [(&str, &[&str]); 7] = [
    ("npm", &["install", "ci", "i"]),
    ("pnpm", &["install", "add"]),
    ("yarn", &["install", "add"]),
    ("pip", &["install"]),
    ("pip3", &["install"]),
    ("cargo", &["add", "fetch"]),
    ("uv", &["add", "sync"]),
];

/// Whether the output of a command, and the files that it writes, come from this computer.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Origin {
    pub output: bool,
    pub files: bool,
}

/// `is_ours` says no for a path outside of the workspace, for a file that got something from
/// elsewhere, and for a folder with such a file.
pub fn origin(command: &str, is_ours: impl Fn(&str) -> bool) -> Origin {
    let nowhere = Origin { output: false, files: false };
    let Some(line) = Line::parse(command) else { return nowhere };
    let is_ours = |word: &str| is_ours(&line.path(word)) && (!line.is_vague || is_ours(word));
    let mut origin = Origin { output: true, files: true };
    for all in &line.programs {
        let words = without_starters(all);
        if !is_local(words) {
            return nowhere;
        }
        let (name, words) = (words[0].as_str(), &words[1..]);
        let first = first_of(words);
        // These look at everything in the folder without saying so.
        let looks_around = line.is_vague && words.iter().any(|word| word.contains(['*', '?', '[']))
            || name == "git" && !GIT_NAMES.contains(&first)
            || name == "rg"
            || name == "grep"
                && words.iter().any(|word| is_option(word) && word.contains(['r', 'R']))
            // It gets the names of files from the program before.
            || all[0] == "xargs";
        let is_ours = words.iter().all(|word| is_ours(word)) && (!looks_around || is_ours("."));
        // What one part wrote, the next one may read.
        origin.files &= is_ours;
        origin.output &= origin.files || NAMES_ONLY.contains(&name);
    }
    origin
}

/// The words of a program that isn't only there to start another one. Never empty.
fn without_starters(all: &[String]) -> &[String] {
    // Such as `RUST_LOG=debug cargo test`.
    let is_setting = |word: &&String| word.contains('=') && !word.starts_with('-');
    let settings = all.iter().take_while(is_setting).count();
    let words = if settings < all.len() { &all[settings..] } else { all };
    let starter = STARTERS.iter().find(|starter| {
        words.len() > starter.len() && starter.iter().zip(words).all(|(one, other)| one == other)
    });
    starter.map_or(words, |starter| without_starters(&words[starter.len()..]))
}

fn first_of(words: &[String]) -> &str {
    words.iter().find(|word| !word.starts_with('-')).map_or("", String::as_str)
}

fn is_local(words: &[String]) -> bool {
    let (name, words) = (words[0].as_str(), &words[1..]);
    if let [only] = words
        && ["--version", "--help", "-V"].contains(&only.as_str())
        && !name.contains('/')
    {
        return true;
    }
    if name == "find" {
        return !words.iter().any(|word| word.starts_with("-exec") || word.starts_with("-ok"));
    }
    let first = first_of(words);
    READERS.iter().any(|reader| reader.name == name)
        || LOCAL.iter().any(|(local, firsts)| {
            *local == name && (firsts.is_empty() || first.is_empty() || firsts.contains(&first))
        })
}

/// The one program of a command that nobody knows, when it is a file here: `python3 a.py` or
/// `./build.sh`. The person can trust it once, whatever its options are.
pub fn script_of(command: &str) -> Option<String> {
    let line = Line::parse(command)?;
    let programs = line.programs.iter().map(|all| without_starters(all));
    let mut unknown = programs.filter(|words| !is_local(words));
    let words = unknown.next()?;
    let is_path = |word: &String| !is_option(word) && word != "-" && !word.is_empty();
    let script = match (words[0].as_str(), words.get(1)) {
        ("cargo", Some(run)) if run == "run" => "cargo run".into(),
        (name, _) if name.contains('/') => name.into(),
        (name, Some(file)) if RUNNERS.contains(&name) && is_path(file) => format!("{name} {file}"),
        _ => return None,
    };
    unknown.next().is_none().then_some(script)
}

/// The folder that a command works in, from the workspace.
pub fn folder_of(command: &str) -> Option<String> {
    Line::parse(command).map(|line| line.path("."))
}

/// Whether a command only gets packages. Nobody has to read what it says when it worked.
pub fn installs(command: &str) -> bool {
    let Some(line) = Line::parse(command) else { return false };
    let mut programs = line.programs.iter();
    programs.all(|words| {
        let first = words.get(1).map_or("", String::as_str);
        INSTALLERS.iter().any(|(name, firsts)| *name == words[0] && firsts.contains(&first))
    })
}
