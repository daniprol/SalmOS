//! Names that lead somewhere else on Windows, although they look like files in the workspace.

use std::path::{Path, PathBuf};

/// Names of devices, in every folder and with every ending.
const DEVICES: [&str; 6] = ["con", "prn", "aux", "nul", "conin$", "conout$"];
/// These have a number behind them.
const PORTS: [&str; 2] = ["com", "lpt"];

/// Whether every part of a path is an ordinary name there. `/` is the only way to write a folder, so
/// that a path means the same everywhere in SalmOS.
///
/// - `C:notes` is on a disk, and `notes.txt:hidden` is a second content of the file.
/// - Windows takes the dots and spaces at the end away, so `.trash.` would be the trash.
pub fn are_ordinary(path: &str) -> bool {
    let is_ordinary = |name: &str| {
        matches!(name, "" | "." | "..")
            || !name.contains(['\\', ':', '*', '?', '"', '<', '>', '|'])
                && !name.contains(|letter: char| letter.is_control())
                && !name.ends_with(['.', ' '])
                && !is_device(name)
    };
    path.split('/').all(is_ordinary)
}

fn is_device(name: &str) -> bool {
    let start = name.split('.').next().unwrap_or(name).trim_end().to_lowercase();
    let is_port = PORTS.iter().any(|port| {
        let number = start.strip_prefix(port).map(|rest| rest.chars().collect::<Vec<_>>());
        matches!(number.as_deref(), Some(['0'..='9' | '¹' | '²' | '³']))
    });
    is_port || DEVICES.contains(&&*start)
}

/// Windows gives real paths as `\\?\C:\Users`, which many programs don't understand as the folder
/// that they are started in.
pub fn plain(path: PathBuf) -> PathBuf {
    let is_on_disk = |rest: &&str| rest.as_bytes().get(1) == Some(&b':');
    let plain = path.to_str().and_then(|text| text.strip_prefix(r"\\?\")).filter(is_on_disk);
    plain.map(PathBuf::from).unwrap_or(path)
}

/// A path as SalmOS writes it everywhere.
pub fn with_slashes(path: &Path) -> String {
    let path = path.to_string_lossy();
    if cfg!(windows) { path.replace('\\', "/") } else { path.into_owned() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_that_mean_something_else_on_windows_are_found() {
        for path in [
            "C:notes.txt",
            "C:/Windows",
            r"..\secret.txt",
            r"notes\a.txt",
            r"\\server\share",
            "notes.txt:hidden",
            "notes.txt::$DATA",
            "NUL",
            "docs/nul.txt",
            "Con .txt",
            "com1",
            "LPT9.log",
            "com²",
            "CONIN$",
            ".trash./a.txt",
            ".trash /a.txt",
            "docs.../a.txt",
            "what?.txt",
            "a\u{1}b",
        ] {
            assert!(!are_ordinary(path), "{path}");
        }
        for path in [
            ".",
            "./a.txt",
            "../a.txt",
            "/etc/passwd",
            "a//b",
            "docs/",
            ".trash/a.txt",
            "console.log",
            "com",
            "com10",
            "nullable.rs",
            "Mr. Smith/über uns.txt",
        ] {
            assert!(are_ordinary(path), "{path}");
        }
    }

    #[test]
    fn only_the_long_form_of_a_disk_gets_short() {
        for (path, expected) in [
            (r"\\?\C:\Users\ana", r"C:\Users\ana"),
            (r"\\?\UNC\server\share", r"\\?\UNC\server\share"),
            ("/home/ana", "/home/ana"),
        ] {
            assert_eq!(plain(path.into()), PathBuf::from(expected));
        }
    }
}
