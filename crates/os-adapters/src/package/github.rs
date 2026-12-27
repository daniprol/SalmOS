//! A package in a public repository on GitHub: `salmos.json`, the file that it begins with, and `CHANGES.md`.
//!
//! It asks the same address as `git clone` and the plain files, and not GitHub's API: that one answers only
//! 60 questions an hour without an account, and looking for updates would use them up.

use base64::Engine;
use base64::prelude::BASE64_STANDARD;
use os_core::package::{CHANGES, MANIFEST};
use os_core::{OsError, Package, PackageSource, PackedFile, tr_with};

use super::{MAX_BYTES, ask, beginning, content};

/// How much of the list of all branches is needed. The newest commit comes first.
const BEGINNING: u64 = 4096;
/// The length of the name of a commit.
const COMMIT: usize = 40;

pub struct Places {
    /// Where repositories are.
    pub git: String,
    /// Where their files are.
    pub files: String,
}

impl Default for Places {
    fn default() -> Self {
        Places {
            git: "https://github.com".into(),
            files: "https://raw.githubusercontent.com".into(),
        }
    }
}

pub fn read(repo: &str, places: &Places) -> Result<(Package, PackageSource), OsError> {
    let commit = newest_commit(repo, places)?;
    // All files are from the same moment, also when the author changes them right now.
    let file = |path: &str| -> Result<Option<Vec<u8>>, OsError> {
        let answer = ask(&format!("{}/{repo}/{commit}/{path}", places.files))?;
        if answer.status().as_u16() == 404 {
            Ok(None)
        } else {
            content(answer, MAX_BYTES).map(Some)
        }
    };
    let manifest = file(MANIFEST)?.ok_or_else(|| {
        OsError::Web(tr_with(
            "{repo} has no file salmos.json, so it is no package for SalmOS",
            &[("repo", &repo)],
        ))
    })?;
    let mut package = Package::read(&String::from_utf8_lossy(&manifest))?;
    let entry = package.entry.clone();
    if !entry.is_empty() && !package.files.contains_key(&entry) {
        let bytes = file(&entry)?.ok_or_else(|| {
            let known: [(&str, &dyn std::fmt::Display); 2] = [("repo", &repo), ("file", &entry)];
            OsError::Web(tr_with("the file {file} is missing in {repo}", &known))
        })?;
        package.files.insert(entry, packed(bytes));
    }
    if package.news.is_empty()
        && let Some(changes) = file(CHANGES)?
    {
        package.news = newest(&String::from_utf8_lossy(&changes));
    }
    Ok((package, PackageSource::Repo { repo: repo.into(), commit }))
}

/// The commit that somebody gets who clones the repository now.
fn newest_commit(repo: &str, places: &Places) -> Result<String, OsError> {
    let address = format!("{}/{repo}.git/info/refs?service=git-upload-pack", places.git);
    let answer = ask(&address)?;
    // GitHub doesn't say whether a repository is private or not there at all.
    if [401, 403, 404].contains(&answer.status().as_u16()) {
        return Err(OsError::Web(tr_with(
            "GitHub has no public repository {repo}",
            &[("repo", &repo)],
        )));
    }
    let site = super::site_of(&answer);
    let list = beginning(answer, BEGINNING)?;
    let before = list.split_once(" HEAD").map_or("", |(before, _)| before);
    let commit = before.len().checked_sub(COMMIT).and_then(|start| before.get(start..));
    let commit = commit.filter(|commit| commit.chars().all(|it| it.is_ascii_hexdigit()));
    commit.map(String::from).ok_or_else(|| {
        let known: [(&str, &dyn std::fmt::Display); 2] = [("site", &site), ("repo", &repo)];
        OsError::Web(tr_with("{site} says nothing about the files of {repo}", &known))
    })
}

fn packed(bytes: Vec<u8>) -> PackedFile {
    match String::from_utf8(bytes) {
        Ok(text) => PackedFile::Text(text),
        Err(error) => PackedFile::Bytes { base64: BASE64_STANDARD.encode(error.as_bytes()) },
    }
}

/// The part about the newest version, which is below the first `## `. Without such titles, it is all of it.
fn newest(changes: &str) -> String {
    let lines: Vec<&str> = changes.lines().collect();
    let is_title = |line: &&str| line.starts_with("## ");
    let news = match lines.iter().position(is_title) {
        Some(title) => {
            let rest = &lines[title + 1..];
            &rest[..rest.iter().position(is_title).unwrap_or(rest.len())]
        }
        None => &lines[..],
    };
    news.join("\n").trim().into()
}

#[cfg(test)]
mod tests {
    use super::super::website::{page, website};
    use super::*;

    const HEAD: &str = "/ana/trips.git/info/refs?service=git-upload-pack";
    const COMMIT: &str = "0123456789abcdef0123456789abcdef01234567";
    const TRIPS: &str =
        r#"{ "id": "trips", "name": "Trips", "version": "1.2", "may": ["fs_read"] }"#;

    fn refs() -> String {
        format!("001e# service=git-upload-pack\n00000153{COMMIT} HEAD\0multi_ack\n003f{COMMIT} x\n")
    }

    /// Reads `ana/trips` from a GitHub on this computer that has only these files.
    fn read_with(files: &[(&str, &[u8])]) -> Result<(Package, PackageSource), OsError> {
        let mut pages = vec![(HEAD.to_string(), page("200 OK", refs().as_bytes()))];
        for (path, content) in files {
            pages.push((format!("/ana/trips/{COMMIT}/{path}"), page("200 OK", content)));
        }
        let here = website(pages);
        read("ana/trips", &Places { git: here.clone(), files: here })
    }

    #[test]
    fn a_repository_is_a_package_with_its_newest_commit() {
        let changes = "# Trips\n\n## 1.2\n\n- Sorts by date\n\n## 1.1\n\n- Old\n";
        let files: [(&str, &[u8]); 3] = [
            ("salmos.json", TRIPS.as_bytes()),
            ("app.lua", b"app = {}"),
            ("CHANGES.md", changes.as_bytes()),
        ];
        let (package, source) = read_with(&files).unwrap();
        assert_eq!(package.code(), Some("app = {}"));
        assert_eq!((package.version.as_str(), package.news.as_str()), ("1.2", "- Sorts by date"));
        let expected = PackageSource::Repo { repo: "ana/trips".into(), commit: COMMIT.into() };
        assert_eq!(source, expected);
        // What is new is not needed.
        assert_eq!(read_with(&files[..2]).unwrap().0.news, "");
    }

    #[test]
    fn a_program_that_is_no_text_is_kept_as_it_is() {
        let wasm = TRIPS.replace("\"may\"", "\"entry\": \"app.wasm\", \"may\"");
        let files: [(&str, &[u8]); 2] =
            [("salmos.json", wasm.as_bytes()), ("app.wasm", b"\0asm\xff")];
        let package = read_with(&files).unwrap().0;
        let expected = PackedFile::Bytes { base64: "AGFzbf8=".into() };
        assert_eq!((package.code(), &package.files["app.wasm"]), (None, &expected));
    }

    #[test]
    fn a_problem_says_what_is_missing() {
        let problem = |files: &[(&str, &[u8])]| read_with(files).unwrap_err().to_string();
        assert!(problem(&[]).contains("has no file salmos.json"));
        assert!(problem(&[("salmos.json", TRIPS.as_bytes())]).contains("app.lua is missing"));
        let here = website(vec![(HEAD.into(), page("401 Unauthorized", b""))]);
        let error = read("ana/trips", &Places { git: here.clone(), files: here }).unwrap_err();
        assert!(error.to_string().contains("no public repository ana/trips"), "{error}");
        let here = website(vec![(HEAD.into(), page("200 OK", b"<html>"))]);
        let error = read("ana/trips", &Places { git: here.clone(), files: here }).unwrap_err();
        assert!(error.to_string().contains("says nothing"), "{error}");
    }
}
