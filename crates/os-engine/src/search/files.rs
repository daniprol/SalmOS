//! Finds files in the workspace by their name or their text. What is hidden or named in a
//! `.gitignore` is left out. Links are not followed, so that nothing outside is found.

use std::cmp::Reverse;
use std::io::Read;
use std::path::Path;

use ignore::WalkBuilder;
use serde::Serialize;
use serde_json::{Value, json};

use super::words::Words;
use crate::effects::beneath;
use crate::permissions::paths::is_private;

/// Larger folders are found in part.
const MAX_FILES: usize = 50_000;
const MAX_FILE_BYTES: u64 = 1024 * 1024;
/// How much text one search reads, so that it always ends soon.
const MAX_READ_BYTES: u64 = 64 * 1024 * 1024;
const MAX_LINE: usize = 160;
/// How much one search of an app can find.
const MAX_FOUND_FILES: usize = 200;
const MAX_FOUND_LINES: usize = 1000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileName {
    /// Relative to the workspace, with `/` on every computer.
    pub path: String,
    pub is_dir: bool,
}

impl FileName {
    /// The part after the last slash.
    pub fn name(&self) -> &str {
        self.path.rsplit('/').next().unwrap_or_default()
    }

    /// The folder that it is in. `None` at the top.
    pub fn folder(&self) -> Option<&str> {
        self.path.rsplit_once('/').map(|(folder, _)| folder)
    }

    fn is_in(&self, folder: &str) -> bool {
        ["", "."].contains(&folder)
            || self.path.strip_prefix(folder).is_some_and(|rest| rest.starts_with('/'))
    }
}

/// A file or folder that fits, with the first line that has the words when its name doesn't.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FileHit {
    pub path: String,
    pub is_dir: bool,
    /// Counts from 1.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub line: Option<usize>,
    /// Where the words begin in it, from 1, when every line was asked for.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub letter: Option<usize>,
    pub text: String,
}

/// Everything in the workspace that a search can find, in the order of the names.
pub fn list(root: &Path) -> Vec<FileName> {
    // Only the rules inside the workspace count: it may itself be in a repository that ignores it.
    let mut walk = WalkBuilder::new(root);
    walk.parents(false).git_global(false).git_exclude(false).require_git(false);
    walk.sort_by_file_name(|a, b| a.cmp(b));
    let entries = walk.build().flatten().filter(|entry| entry.depth() > 0);
    let names = entries.filter_map(|entry| {
        let kind = entry.file_type().filter(|kind| kind.is_file() || kind.is_dir())?;
        let path = entry.path().strip_prefix(root).ok()?;
        let parts: Vec<_> = path.iter().map(|part| part.to_string_lossy()).collect();
        // The walk goes by names, and somebody could have put a link in its way.
        beneath::file(root, path).ok()?;
        Some(FileName { path: parts.join("/"), is_dir: kind.is_dir() })
    });
    names.take(MAX_FILES).collect()
}

/// The files that have the words in one of their lines, up to `most`. Stops when `is_over`.
pub fn find_lines(
    root: &Path,
    files: &[FileName],
    words: &Words,
    most: usize,
    is_over: impl Fn() -> bool,
) -> Vec<FileHit> {
    let hits = texts(root, files, is_over).filter_map(|(file, text)| {
        let (number, line) = (1..).zip(text.lines()).find(|(_, line)| words.are_all_in(line))?;
        Some(hit_in(file, number, None, line))
    });
    hits.take(most).collect()
}

/// Each line with exactly these words.
fn find_every_line(root: &Path, folder: &str, words: &str, most: usize) -> Vec<FileHit> {
    let words = os_core::document::Words::new(words);
    let mut files = list(root);
    files.retain(|file| file.is_in(plain(folder)));
    let hits = texts(root, &files, || false).flat_map(|(file, text)| {
        let lines = (1..).zip(text.lines()).filter_map(|(number, line)| {
            let place = words.in_line(line).into_iter().next()?;
            Some(hit_in(file, number, Some(place.start + 1), line))
        });
        lines.collect::<Vec<_>>()
    });
    hits.take(most).collect()
}

/// What is in the files, as far as they are texts. Stops when `is_over`.
fn texts<'f>(
    root: &Path,
    files: &'f [FileName],
    is_over: impl Fn() -> bool,
) -> impl Iterator<Item = (&'f FileName, String)> {
    let mut bytes_left = MAX_READ_BYTES;
    // The names of private files can be found, but no line of them.
    let texts = files
        .iter()
        .filter(|file| !file.is_dir && !is_private(&file.path))
        .take_while(move |_| !is_over());
    texts.filter_map(move |file| {
        let mut opened = beneath::open(root, Path::new(&file.path)).ok()?;
        let size = opened.metadata().ok()?.len();
        if size > MAX_FILE_BYTES || size > bytes_left {
            return None;
        }
        bytes_left -= size;
        let mut text = String::new();
        opened.read_to_string(&mut text).ok()?;
        // A zero is never in a text.
        (!text.contains('\0')).then_some((file, text))
    })
}

fn hit_in(file: &FileName, line: usize, letter: Option<usize>, text: &str) -> FileHit {
    let text = text.trim().chars().take(MAX_LINE).collect();
    FileHit { path: file.path.clone(), is_dir: false, line: Some(line), letter, text }
}

fn plain(folder: &str) -> &str {
    folder.trim_start_matches("./").trim_end_matches('/')
}

/// The payload of the answer to `Command::FindFiles`.
pub fn answer(root: &Path, folder: &str, words: &str, every_line: bool) -> Value {
    let found = if every_line {
        find_every_line(root, folder, words, MAX_FOUND_LINES)
    } else {
        find(root, folder, words, MAX_FOUND_FILES)
    };
    json!({ "path": folder, "words": words, "found": found })
}

/// First the names that fit, the best one on top, and then the
/// texts.
fn find(root: &Path, folder: &str, words: &str, most: usize) -> Vec<FileHit> {
    let mut words = Words::new(words);
    let mut files = list(root);
    files.retain(|file| file.is_in(plain(folder)));
    let named = by_name(&files, &mut words).into_iter().take(most).map(|(file, _, _)| FileHit {
        path: file.path.clone(),
        is_dir: file.is_dir,
        line: None,
        letter: None,
        text: String::new(),
    });
    let mut hits: Vec<FileHit> = named.collect();
    files.retain(|file| hits.iter().all(|hit| hit.path != file.path));
    let room = most - hits.len();
    hits.extend(find_lines(root, &files, &words, room, || false));
    hits
}

/// The files whose name fits, best first, whether the words mean this name, and the score.
pub fn by_name<'f>(files: &'f [FileName], words: &mut Words) -> Vec<(&'f FileName, bool, u32)> {
    let has_folder = words.as_str().contains('/');
    let named = files.iter().filter_map(|file| {
        let name = if has_folder { &file.path } else { file.name() };
        let score = words.score(name)?;
        Some((file, words.start_a_word_of(name), score))
    });
    let mut named: Vec<_> = named.collect();
    // Of two that fit equally well, the shorter one is meant.
    named.sort_by_key(|(file, is_meant, score)| (Reverse((*is_meant, *score)), file.path.len()));
    named
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;
    use crate::effects::links::{link_file, link_folder};

    fn workspace(files: &[(&str, &str)]) -> tempfile::TempDir {
        let folder = tempfile::tempdir().unwrap();
        for (path, text) in files {
            let full = folder.path().join(path);
            fs::create_dir_all(full.parent().unwrap()).unwrap();
            fs::write(full, text).unwrap();
        }
        folder
    }

    fn paths(hits: &[FileHit]) -> Vec<&str> {
        hits.iter().map(|hit| hit.path.as_str()).collect()
    }

    #[test]
    fn ignored_and_hidden_files_are_left_out() {
        let folder = workspace(&[
            (".gitignore", "target/\n*.log"),
            (".trash/old.txt", "milk"),
            ("target/out.txt", "milk"),
            ("run.log", "milk"),
            ("src/run.log", "milk"),
            ("src/main.rs", "milk"),
        ]);
        let names: Vec<_> = list(folder.path()).into_iter().map(|file| file.path).collect();
        assert_eq!(names, ["src", "src/main.rs"]);
        assert_eq!(paths(&find(folder.path(), ".", "milk", 9)), ["src/main.rs"]);
    }

    #[test]
    fn no_line_of_a_private_file_is_found() {
        let folder = workspace(&[("id_rsa", "milk"), ("a.txt", "milk")]);
        assert_eq!(paths(&find(folder.path(), ".", "milk", 9)), ["a.txt"]);
        assert_eq!(paths(&find(folder.path(), ".", "id_rsa", 9)), ["id_rsa"]);
    }

    #[test]
    fn a_repository_around_the_workspace_does_not_hide_it() {
        let folder = workspace(&[(".gitignore", "/home"), ("home/a.txt", "")]);
        assert_eq!(list(&folder.path().join("home")).len(), 1);
    }

    #[test]
    fn names_come_first_and_then_the_lines() {
        let folder = workspace(&[
            ("a.txt", "one\n  Buy Milk today \nmilk"),
            ("milk.txt", "milk"),
            ("notes/almond milk.txt", ""),
            ("picture.png", "\0milk"),
        ]);
        let hits = find(folder.path(), ".", "milk", 9);
        assert_eq!(paths(&hits), ["milk.txt", "notes/almond milk.txt", "a.txt"]);
        assert_eq!((hits[2].line, hits[2].text.as_str()), (Some(2), "Buy Milk today"));
        assert_eq!(paths(&find(folder.path(), "notes", "milk", 9)), ["notes/almond milk.txt"]);
        assert_eq!(find(folder.path(), ".", "milk", 1).len(), 1);
        assert_eq!(paths(&find(folder.path(), ".", "notes/al", 9)), ["notes/almond milk.txt"]);
    }

    #[test]
    fn every_line_with_exactly_these_words_is_found() {
        let folder = workspace(&[
            ("a.txt", "let milk = 1;\n  oat Milk, milk\nmil k"),
            ("milk.txt", "nothing"),
            ("src/b.txt", "milk"),
        ]);
        let find = |folder_in, words, most| {
            let hits = find_every_line(folder.path(), folder_in, words, most);
            hits.iter().map(|it| (it.path.clone(), it.line, it.letter)).collect::<Vec<_>>()
        };
        let place = |path: &str, line, letter| (path.to_string(), Some(line), Some(letter));
        let all = [place("a.txt", 1, 5), place("a.txt", 2, 7), place("src/b.txt", 1, 1)];
        assert_eq!(find(".", "milk", 9), all);
        assert_eq!(find(".", "milk", 2), all[..2]);
        assert_eq!(find("src", "milk", 9), all[2..]);
        assert_eq!(find(".", "Milk,", 9), all[1..2]);
        assert_eq!(find(".", "milk oat", 9), []);
    }

    #[test]
    fn links_out_of_the_workspace_are_not_followed() {
        let secret = workspace(&[("key.txt", "milk")]);
        let folder = workspace(&[("a.txt", "")]);
        link_folder(secret.path(), folder.path().join("out")).unwrap();
        link_file(secret.path().join("key.txt"), folder.path().join("key")).unwrap();
        assert!(find(folder.path(), ".", "milk", 9).is_empty());
        assert!(find(folder.path(), ".", "key", 9).is_empty());
    }
}
