//! What is known about a shell command before it runs: whether it only reads, here, and where its output
//! is from, in [`local`]. Both have a short list of programs, and whatever is not on it could do
//! anything.
//!
//! [`only_reads`] is the promise behind Auto, so it is strict: an option that is not listed makes the
//! person decide.

mod local;

use super::shell_line::Line;
pub use local::{Origin, folder_of, installs, origin, script_of};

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
    words.iter().all(|word| {
        if is_option(word) {
            FIND.contains(&word.as_str()) || is_number(word)
        } else {
            may_look(word)
        }
    })
}

#[cfg(test)]
mod tests;
