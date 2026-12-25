//! What is known about a shell command before it runs. Two short lists of programs, and whatever is on
//! neither of them could do anything.
//!
//! [`only_reads`] is the promise behind Auto, so it is strict: an option that is not listed makes the
//! person decide. [`origin`] and [`installs`] only say where the output comes from. The agent has no
//! reason to fool them, because once it reads the words of somebody else it asks anyway.

use super::shell_line::Line;

/// A program that can't write, start another program or use the network, as long as its options are
/// among these.
struct Reader {
    name: &'static str,
    /// The letters that its short options may have. `None` for all options.
    options: Option<&'static str>,
    /// What its other words are.
    words: Words,
    /// How many words it may have besides options.
    max_words: usize,
}

#[derive(PartialEq)]
enum Words {
    Text,
    Files,
    /// Files and folders. It says only the names of what is in a folder.
    Paths,
}

/// What a path leads to, after following links.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    /// Nobody may read it without a question.
    OutOfReach,
    Folder,
    /// A file, or nothing.
    File,
}

const fn reader(name: &'static str, options: &'static str) -> Reader {
    Reader { name, options: Some(options), words: Words::Files, max_words: usize::MAX }
}

const fn lister(name: &'static str, options: &'static str) -> Reader {
    Reader { words: Words::Paths, ..reader(name, options) }
}

const fn text(name: &'static str) -> Reader {
    Reader { name, options: None, words: Words::Text, max_words: usize::MAX }
}

/// Not here for a reason: `git` runs programs that the settings of a repository name, `sed` and `awk`
/// can start others, and `grep -r` would look into private files.
const READERS: [Reader; 20] = [
    // Without `-L` and `-H`, which follow links to other folders. The same goes for the next two.
    lister("ls", "1ABCFGRSTUXacdfhiklmnopqrstuvx"),
    lister("du", "acdhs0123456789"),
    lister("tree", "CLadfis0123456789"),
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
const LOCAL: [(&str, &[&str]); 34] = [
    ("cargo", &["build", "check", "clippy", "doc", "fmt", "test"]),
    ("git", &GIT),
    ("go", &["build", "fmt", "test", "vet"]),
    ("npm", &["run", "test"]),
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
    ("make", &[]),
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
    ("sleep", &[]),
    ("test", &[]),
    ("touch", &[]),
    ("true", &[]),
    ("tsc", &[]),
    ("which", &[]),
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

/// Whether a command certainly does nothing but read files that `look_up` allows. The lists are for
/// `sh`: elsewhere `ls` and `cat` mean something else, so there no command counts.
pub fn only_reads(command: &str, is_sh: bool, look_up: impl Fn(&str) -> Place) -> bool {
    let Some(line) = Line::parse(command).filter(|line| is_sh && !line.is_vague) else {
        return false;
    };
    look_up(&line.path(".")) == Place::Folder
        && line.programs.iter().all(|words| {
            let look_up = |word: &str| look_up(&line.path(word));
            program_only_reads(words, look_up)
        })
}

fn program_only_reads(words: &[String], look_up: impl Fn(&str) -> Place) -> bool {
    let Some((name, words)) = words.split_first() else { return false };
    if name == "find" {
        return finds_only(words, |word| look_up(word) != Place::OutOfReach);
    }
    let Some(reader) = READERS.iter().find(|reader| reader.name == name) else { return false };
    let may_be_word = |word: &str| {
        matches!(
            (&reader.words, look_up(word)),
            (Words::Text, _) | (Words::Paths, Place::Folder) | (_, Place::File)
        )
    };
    let is_known = |word: &String| match reader.options {
        Some(letters) => word[1..].chars().all(|letter| letters.contains(letter)),
        None => word != "--" && !word.contains('/'),
    };
    let count = words.iter().take_while(|word| is_option(word)).count();
    let (options, others) = words.split_at(count);
    options.iter().all(is_known)
        && others.len() <= reader.max_words
        // Some systems take an option after another word for one more file.
        && others.iter().all(|word| may_be_word(word) && (!is_option(word) || is_known(word)))
}

fn is_option(word: &str) -> bool {
    word.starts_with('-') && word.len() > 1
}

fn finds_only(words: &[String], may_look: impl Fn(&str) -> bool) -> bool {
    let is_number = |word: &String| {
        let digits = word.trim_start_matches(['-', '+']).trim_end_matches(['c', 'k', 'M', 'G']);
        !digits.is_empty() && digits.chars().all(|letter| letter.is_ascii_digit())
    };
    words.iter().all(|word| match is_option(word) {
        true => FIND.contains(&word.as_str()) || is_number(word),
        false => may_look(word),
    })
}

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
    for words in &line.programs {
        // Such as `RUST_LOG=debug cargo test`.
        let is_setting = |word: &&String| word.contains('=') && !word.starts_with('-');
        let settings = words.iter().take_while(is_setting).count();
        let Some((name, words)) = words[settings..].split_first() else { return nowhere };
        let first = words.iter().find(|word| !word.starts_with('-')).map_or("", String::as_str);
        let is_reader = name == "find" || READERS.iter().any(|reader| reader.name == name);
        let is_local = LOCAL.iter().any(|(local, firsts)| {
            // Without a first word it is something like `cargo --version`.
            local == name && (firsts.is_empty() || first.is_empty() || firsts.contains(&first))
        });
        if !is_reader && !is_local {
            return nowhere;
        }
        // These look at everything in the folder without saying so.
        let looks_around = line.is_vague && words.iter().any(|word| word.contains(['*', '?', '[']))
            || name == "git"
                && !["add", "branch", "commit", "init", "ls-files", "mv", "rm", "status"]
                    .contains(&first)
            || name == "grep"
                && words.iter().any(|word| is_option(word) && word.contains(['r', 'R']));
        let is_ours = words.iter().all(|word| is_ours(word)) && (!looks_around || is_ours("."));
        // What one part wrote, the next one may read.
        origin.files &= is_ours;
        origin.output &= origin.files || NAMES_ONLY.contains(&name.as_str());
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
