//! Fonts that are installed on the computer. They help out when no built-in font has a letter.
//!
//! Nothing is read before the first such letter. Then the names of the font files are listed, and those that
//! are known to be good for its script are tried first. A name never comes from the text.

use std::cell::OnceCell;
use std::collections::HashMap;
use std::ffi::OsStr;
use std::fs::FileType;
use std::path::{Path, PathBuf};

use harfrust::Font as Shaper;

use super::scripts::{Wanted, family, is_special, known};
use super::tables;

/// So many files are listed, and so many are looked into for one letter.
const MOST_FILES: usize = 20_000;
const MOST_TRIED: usize = 600;
/// Folders in folders in the folder of the fonts.
const DEEPEST: usize = 6;
/// These have a box for every letter, or nothing.
const USELESS: [&str; 3] = ["lastresort", "adobeblank", "notdef"];

#[derive(Default)]
pub struct Installed {
    /// `None` until the first letter is missing.
    files: Option<Vec<FontFile>>,
    /// Which files to try, in which order.
    orders: HashMap<Wanted, Vec<usize>>,
    /// What was found for a letter before, also if it was nothing.
    found: HashMap<(Wanted, char), Option<usize>>,
}

struct FontFile {
    path: PathBuf,
    /// See [`family`].
    name: String,
    /// Which letters it has. `None` inside if it can't be read.
    letters: OnceCell<Option<Shaper>>,
}

impl Installed {
    /// A font with this letter, as its number for [`path`](Installed::path).
    pub fn find(&mut self, wanted: Wanted, letter: char) -> Option<usize> {
        if letter.is_control() {
            return None;
        }
        if let Some(found) = self.found.get(&(wanted, letter)) {
            return *found;
        }
        let files = self.files.get_or_insert_with(|| list(&folders()));
        let names = || files.iter().map(|file| file.name.as_str());
        let order = self.orders.entry(wanted).or_insert_with(|| order(names(), wanted));
        let found = order.iter().copied().find(|number| files[*number].has(letter));
        self.found.insert((wanted, letter), found);
        found
    }

    pub fn path(&self, number: usize) -> Option<&Path> {
        self.files.as_ref()?.get(number).map(|file| file.path.as_path())
    }

    /// Never offers this font again, because it is broken.
    pub fn forget(&mut self, number: usize) {
        if let Some(file) = self.files.as_mut().and_then(|files| files.get_mut(number)) {
            file.letters = OnceCell::from(None);
        }
        self.found.retain(|_, found| *found != Some(number));
    }
}

impl FontFile {
    fn new(path: PathBuf) -> Option<FontFile> {
        let name = family(&path.file_stem()?.to_string_lossy());
        let is_useful = !USELESS.iter().any(|useless| name.contains(useless));
        is_useful.then(|| FontFile { path, name, letters: OnceCell::new() })
    }

    fn has(&self, letter: char) -> bool {
        let letters = self.letters.get_or_init(|| tables::letters(&self.path));
        letters.as_ref().is_some_and(|font| font.charmap().map_unicode(letter).is_some())
    }
}

/// Which fonts to try, in which order: those that are known to be good, those with the script in their
/// name, and then all others, those for plain text first.
fn order<'a>(names: impl Iterator<Item = &'a str>, wanted: Wanted) -> Vec<usize> {
    let known = known(wanted);
    let best: Vec<&str> = known.names.split_whitespace().collect();
    let rank = |name: &str| match best.iter().position(|best| *best == name) {
        Some(at) => Some(at),
        None if !known.word.is_empty() && name.contains(known.word) => Some(best.len()),
        None => known.or_any.then_some(best.len() + 1),
    };
    let ranks = names
        .enumerate()
        .filter_map(|(number, name)| rank(name).map(|rank| (rank, is_special(name), number)));
    let mut ranks: Vec<_> = ranks.collect();
    ranks.sort_unstable();
    ranks.into_iter().map(|(_, _, number)| number).take(MOST_TRIED).collect()
}

/// The font files in some folders and the folders in them.
fn list(folders: &[PathBuf]) -> Vec<FontFile> {
    let mut files = Vec::new();
    let mut open: Vec<_> = folders.iter().rev().map(|folder| (folder.clone(), 0)).collect();
    let mut seen = 0;
    while let Some((folder, depth)) = open.pop() {
        let Ok(entries) = folder.read_dir() else { continue };
        let mut entries: Vec<_> = entries.flatten().collect();
        entries.sort_by_key(|entry| entry.file_name());
        for entry in entries {
            let path = entry.path();
            let is_folder = |is: FileType| is.is_dir() || is.is_symlink() && path.is_dir();
            if is_font(&path) {
                files.extend(FontFile::new(path));
            } else if depth < DEEPEST && entry.file_type().is_ok_and(is_folder) {
                open.push((path, depth + 1));
            }
            seen += 1;
            if seen == MOST_FILES {
                return files;
            }
        }
    }
    files
}

fn is_font(path: &Path) -> bool {
    let end = path.extension().and_then(OsStr::to_str).unwrap_or_default();
    ["ttf", "otf", "ttc", "otc"].iter().any(|font| end.eq_ignore_ascii_case(font))
}

/// Where this computer has its fonts. A web page has none, and the tests must not depend on them.
fn folders() -> Vec<PathBuf> {
    if cfg!(any(test, target_family = "wasm")) {
        return Vec::new();
    }
    let place =
        |name: &str, below: &str| std::env::var_os(name).map(|at| Path::new(&at).join(below));
    if cfg!(windows) {
        let own = place("LOCALAPPDATA", r"Microsoft\Windows\Fonts");
        return place("SystemRoot", "Fonts").into_iter().chain(own).collect();
    }
    if cfg!(target_os = "macos") {
        let own = place("HOME", "Library/Fonts");
        let all = ["/System/Library/Fonts", "/Library/Fonts"].map(PathBuf::from);
        return all.into_iter().chain(own).collect();
    }
    let own = [
        place("XDG_DATA_HOME", "fonts"),
        place("HOME", ".local/share/fonts"),
        place("HOME", ".fonts"),
    ];
    let all =
        ["/usr/local/share/fonts", "/usr/share/fonts", "/run/current-system/sw/share/X11/fonts"];
    let mut folders: Vec<_> = own.into_iter().flatten().chain(all.map(PathBuf::from)).collect();
    folders.dedup();
    folders
}

#[cfg(test)]
mod tests {
    use harfrust::Script;

    use super::*;

    fn ordered(names: &[&'static str], wanted: Wanted) -> Vec<&'static str> {
        order(names.iter().copied(), wanted).into_iter().map(|number| names[number]).collect()
    }

    #[test]
    fn known_fonts_come_first_and_bold_ones_last() {
        let names = ["abold", "aplain", "notosansthailooped", "notosansthai", "tahoma"];
        let thai = ordered(&names, Wanted::Letters(Script::THAI));
        assert_eq!(thai, ["tahoma", "notosansthai", "notosansthailooped", "aplain", "abold"]);
        let emoji = ordered(&["aplain", "myemoji", "seguiemj"], Wanted::Emoji);
        assert_eq!(emoji, ["seguiemj", "myemoji"]);
        assert!(ordered(&names, Wanted::Letters(Script::UNKNOWN)).is_empty());
    }

    #[test]
    fn a_letter_is_found_in_the_files_of_a_folder() {
        let folder = Path::new(env!("CARGO_MANIFEST_DIR"));
        let mut fonts =
            Installed { files: Some(list(&[folder.to_path_buf()])), ..Default::default() };
        let found = fonts.find(Wanted::Letters(Script::COMMON), '→').unwrap();
        assert!(fonts.path(found).unwrap().starts_with(folder.join("fonts")));
        fonts.forget(found);
        assert_ne!(fonts.find(Wanted::Letters(Script::COMMON), '→'), Some(found));
        assert_eq!(fonts.find(Wanted::Letters(Script::HAN), '中'), None);
        assert_eq!(fonts.find(Wanted::Letters(Script::COMMON), '\u{7}'), None);
    }
}
