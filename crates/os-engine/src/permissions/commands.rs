//! What is known about a shell command before it runs. Two short lists of programs, and whatever is on
//! neither of them could do anything.
//!
//! [`only_reads`] is the promise behind Auto, so it is strict: an option that is not listed makes the
//! person decide. [`is_local`] and [`installs`] only say where the output comes from. The agent has no
//! reason to fool them, because once it reads the words of somebody else it asks anyway.

use super::shell_line::Line;

/// A program that can't write, start another program or use the network, as long as its options are
/// among these.
struct Reader {
    name: &'static str,
    /// The letters that its short options may have. `None` for all options.
    options: Option<&'static str>,
    /// Its other words are no paths.
    is_text: bool,
    /// How many words it may have besides options.
    max_words: usize,
}

const fn reader(name: &'static str, options: &'static str) -> Reader {
    Reader { name, options: Some(options), is_text: false, max_words: usize::MAX }
}

const fn text(name: &'static str) -> Reader {
    Reader { name, options: None, is_text: true, max_words: usize::MAX }
}

/// Not here for a reason: `git` runs programs that the settings of a repository name, `sed` and `awk`
/// can start others, and `grep -r` would look into private files.
const READERS: [Reader; 20] = [
    Reader { options: None, ..reader("ls", "") },
    Reader { options: None, ..reader("cat", "") },
    Reader { options: None, ..reader("head", "") },
    Reader { options: None, ..reader("cut", "") },
    // Without `-f`, which never ends.
    reader("tail", "cnqv0123456789"),
    reader("wc", "clmwL"),
    reader("grep", "ABCEFHLcehilmnoqsvwx0123456789"),
    // Without `-o`, which writes a file.
    reader("sort", "bdfghiknrstuV0123456789,."),
    // The second word would be a file to write.
    Reader { max_words: 1, ..reader("uniq", "cdiu") },
    reader("diff", "BNbiquwy0123456789"),
    reader("du", "acdhs0123456789"),
    reader("tree", "CLadfis0123456789"),
    reader("sha256sum", "b"),
    reader("md5sum", "b"),
    text("echo"),
    text("tr"),
    text("basename"),
    text("dirname"),
    Reader { options: Some(""), max_words: 0, ..text("pwd") },
    Reader { options: Some(""), max_words: 0, ..text("whoami") },
];

/// What `find` may do: it can also delete files and start programs.
const FIND: [&str; 12] = [
    "-name",
    "-iname",
    "-path",
    "-type",
    "-maxdepth",
    "-mindepth",
    "-size",
    "-mtime",
    "-mmin",
    "-empty",
    "-o",
    "-print",
];

/// Programs whose output is about files here, besides those above. Some are only local with one of
/// these first words.
const LOCAL: [(&str, &[&str]); 30] = [
    ("cargo", &["build", "check", "clippy", "doc", "fmt", "test"]),
    ("git", &GIT),
    ("go", &["build", "fmt", "test", "vet"]),
    ("npm", &["test"]),
    ("awk", &[]),
    ("chmod", &[]),
    ("clang", &[]),
    ("cmp", &[]),
    ("cp", &[]),
    ("date", &[]),
    ("eslint", &[]),
    ("false", &[]),
    ("file", &[]),
    ("gcc", &[]),
    ("javac", &[]),
    ("jq", &[]),
    ("ln", &[]),
    ("mkdir", &[]),
    ("mv", &[]),
    ("mypy", &[]),
    ("prettier", &[]),
    ("printf", &[]),
    ("pytest", &[]),
    ("rm", &[]),
    ("ruff", &[]),
    ("rustc", &[]),
    ("sed", &[]),
    ("touch", &[]),
    ("true", &[]),
    ("tsc", &[]),
];
const GIT: [&str; 18] = [
    "add",
    "blame",
    "branch",
    "checkout",
    "commit",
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
];

/// Programs that say something about files, but not what is in them.
const NAMES_ONLY: [&str; 16] = [
    "basename", "chmod", "cp", "dirname", "du", "echo", "find", "ln", "ls", "mkdir", "mv", "pwd",
    "rm", "touch", "tree", "wc",
];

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

/// Whether a command certainly does nothing but read files that `may_read` allows.
pub fn only_reads(command: &str, may_read: impl Fn(&str) -> bool) -> bool {
    let Some(line) = Line::parse(command) else { return false };
    // A path with a `cd` in front could be a link.
    let folder = line.path(".");
    !line.is_vague
        && may_read(&folder)
        && line
            .programs
            .iter()
            .all(|words| program_only_reads(words, |word| may_read(&line.path(word))))
}

fn program_only_reads(words: &[String], may_read: impl Fn(&str) -> bool) -> bool {
    let Some((name, words)) = words.split_first() else { return false };
    let is_option = |word: &&String| word.starts_with('-') && word.len() > 1;
    if name == "find" {
        let mut options = words.iter().filter(is_option);
        let mut paths = words.iter().filter(|word| !is_option(word));
        return options.all(|word| FIND.contains(&word.as_str()))
            && paths.all(|word| may_read(word));
    }
    let Some(reader) = READERS.iter().find(|reader| reader.name == name) else { return false };
    // Some systems take everything after the first other word for a path, also with a `-`.
    let count = words.iter().take_while(is_option).count();
    let (options, others) = words.split_at(count);
    let is_known = |word: &String| match reader.options {
        Some(letters) => word[1..].chars().all(|letter| letters.contains(letter)),
        None => word != "--" && !word.contains('/'),
    };
    options.iter().all(is_known)
        && others.len() <= reader.max_words
        && (reader.is_text || !others.iter().any(|word| is_option(&word)))
        && (reader.is_text || others.iter().all(|word| may_read(word)))
}

/// Whether the output of a command, and the files that it writes, come from this computer. `is_ours`
/// says no for a path outside of the workspace and for a file that got something from elsewhere.
pub struct Origin {
    pub output: bool,
    pub files: bool,
}

pub fn origin(command: &str, is_ours: impl Fn(&str) -> bool) -> Origin {
    let nowhere = Origin { output: false, files: false };
    let Some(line) = Line::parse(command) else { return nowhere };
    let mut origin = Origin { output: true, files: true };
    for words in &line.programs {
        let Some((name, words)) = words.split_first() else { return nowhere };
        let first = words.iter().find(|word| !word.starts_with('-')).map_or("", String::as_str);
        let is_reader = name == "find" || READERS.iter().any(|reader| reader.name == name);
        let mut local = LOCAL.iter().filter(|(local, _)| local == name);
        if !is_reader && !local.any(|(_, firsts)| firsts.is_empty() || firsts.contains(&first)) {
            return nowhere;
        }
        // These look at everything in the folder without saying so.
        let looks_around = line.is_vague
            || name == "git" && ["blame", "diff", "grep", "log", "show"].contains(&first)
            || name == "grep"
                && words.iter().any(|word| word.starts_with('-') && word.contains(['r', 'R']));
        let is_ours = words.iter().all(|word| is_ours(&line.path(word)))
            && (!looks_around || is_ours(&line.path(".")));
        origin.files &= is_ours;
        origin.output &= is_ours || NAMES_ONLY.contains(&name.as_str());
    }
    origin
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

#[cfg(test)]
mod tests;
