//! A package in a public repository on GitHub: the file that says what it is, the one that it begins with, and
//! `CHANGES.md`. Where they are is in [`Address`].
//!
//! It asks the same address as `git clone` and the plain files, and not GitHub's API: that one answers only
//! 60 questions an hour without an account, and looking for updates would use them up. Only an address with
//! a commit needs it, and such an app has no updates, and a folder with a skill, once for each look.

use std::fmt::Display;

use base64::Engine;
use base64::prelude::BASE64_STANDARD;
use os_core::checks::fingerprint;
use os_core::language::fill;
use os_core::package::{Address, CHANGES, Moment, newest};
use os_core::skill::SKILL_FILE;
use os_core::{OsError, Package, PackageSource, PackedFile, tr};
use serde_json::Value;
use sha2::{Digest, Sha256};

use super::{MAX_BYTES, ask, beginning, content, skill};

/// The main branch is the first in the list of all branches and tags.
const FIRST: u64 = 4096;
/// Some fifty thousand branches, tags and requests to merge.
const LIST: u64 = 4 * 1024 * 1024;

pub struct Places {
    /// Where repositories are.
    pub git: String,
    /// Where their files are.
    pub files: String,
    pub api: String,
}

impl Default for Places {
    fn default() -> Self {
        Places {
            git: "https://github.com".into(),
            files: "https://raw.githubusercontent.com".into(),
            api: "https://api.github.com".into(),
        }
    }
}

pub fn read(address: &Address, places: &Places) -> Result<(Package, PackageSource), OsError> {
    let Moment { commit, is_fixed } = moment(address, places)?;
    // All files are from the same moment, also when the author changes them right now.
    let file = |path: &str| -> Result<Option<Vec<u8>>, OsError> {
        let answer = ask(&format!("{}/{}/{commit}/{path}", places.files, address.repo))?;
        if answer.status().as_u16() == 404 {
            Ok(None)
        } else {
            content(answer, MAX_BYTES).map(Some)
        }
    };
    // The beginning of a commit could be another one some day.
    let mut exact = address.clone();
    if address.may_be_commit() && commit.starts_with(&address.version.to_lowercase()) {
        exact.version = commit.clone();
    }
    let repo = exact.to_string();
    let path = address.manifest();
    let Some(manifest) = file(&path)? else {
        let skill = address.beside(SKILL_FILE);
        if address.is_file() || file(&skill)?.is_none() {
            return Err(problem(
                tr("{repo} has no file {file} and no {skill}, so there is nothing for SalmOS"),
                &[("repo", &address.repo), ("file", &path), ("skill", &skill)],
            ));
        }
        let (package, fingerprint) = skill::read(address, &commit, places)?;
        return Ok((package, PackageSource::Repo { repo, commit, is_fixed, fingerprint }));
    };
    let manifest = String::from_utf8(manifest);
    let manifest = manifest.map_err(|_| OsError::Web(tr("that file is no text").into()))?;
    let manifest_hash = hash(manifest.trim_start_matches('\u{feff}').as_bytes());
    let mut entry_hash = None;
    let mut package = if address.is_file() {
        Package::of_file(&path, &manifest)?
    } else {
        Package::read(&manifest)?
    };
    if !package.entry.is_empty() && !package.files.contains_key(&package.entry) {
        let path = address.beside(&package.entry);
        let bytes = file(&path)?.ok_or_else(|| {
            problem(
                tr("the file {file} is missing in {repo}"),
                &[("repo", &address.repo), ("file", &path)],
            )
        })?;
        entry_hash = Some(hash(&bytes));
        package.files.insert(package.entry.clone(), packed(bytes));
    }
    // Files in one folder would all have the same news.
    if package.news.is_empty()
        && !address.is_file()
        && let Some(changes) = file(&address.beside(CHANGES))?
    {
        package.news = newest(&String::from_utf8_lossy(&changes));
    }
    let fingerprint = fingerprint(&manifest_hash, entry_hash.as_deref());
    Ok((package, PackageSource::Repo { repo, commit, is_fixed, fingerprint }))
}

/// The SHA-256 in hex.
pub fn hash(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|byte| format!("{byte:02x}")).collect()
}

/// The commit that somebody gets now who asks for this version.
fn moment(address: &Address, places: &Places) -> Result<Moment, OsError> {
    let (repo, version) = (&address.repo, &address.version);
    let answer = ask(&format!("{}/{}", places.git, address.refs()))?;
    // GitHub doesn't say whether a repository is private or not there at all.
    if [401, 403, 404].contains(&answer.status().as_u16()) {
        return Err(problem(tr("GitHub has no public repository {repo}"), &[("repo", repo)]));
    }
    let site = super::site_of(&answer);
    let list = beginning(answer, if version.is_empty() { FIRST } else { LIST })?;
    if let Some(found) = address.find(&list) {
        return Ok(found);
    }
    let main = Address { version: String::new(), ..address.clone() }.find(&list);
    let main = main.ok_or_else(|| {
        problem(
            tr("{site} says nothing about the files of {repo}"),
            &[("site", &site), ("repo", repo)],
        )
    })?;
    if address.may_be_commit()
        && let Some(commit) = commit_before(address, &main.commit, places)?
    {
        return Ok(Moment { commit, is_fixed: true });
    }
    let words = tr("{repo} has no branch or tag {version}, and no such commit in its main branch");
    Err(problem(words, &[("repo", repo), ("version", version)]))
}

/// The whole name of a commit, when it is in the history of the main branch.
///
/// GitHub also gives out the commits of copies of a repository as if they were its own. So without this
/// question, anybody could make an address that looks like somebody else's.
fn commit_before(
    address: &Address,
    main: &str,
    places: &Places,
) -> Result<Option<String>, OsError> {
    let (api, Address { repo, version, .. }) = (&places.api, address);
    let answer = ask(&format!("{api}/repos/{repo}/compare/{main}...{version}?per_page=1"))?;
    if [404, 422].contains(&answer.status().as_u16()) {
        return Ok(None);
    }
    let answer: Value = serde_json::from_slice(&content(answer, MAX_BYTES)?)?;
    let is_before = ["behind", "identical"].iter().any(|it| answer["status"] == *it);
    let commit = answer["merge_base_commit"]["sha"].as_str().filter(|_| is_before);
    // The end of all doubts: GitHub answers about the commit that was asked for.
    let commit = commit.filter(|it| it.starts_with(&version.to_lowercase()));
    Ok(commit.map(String::from))
}

fn problem(words: &str, known: &[(&str, &dyn Display)]) -> OsError {
    OsError::Web(fill(words, known))
}

/// A file of a package. What is no text is kept too, such as a compiled app.
pub fn packed(bytes: Vec<u8>) -> PackedFile {
    match String::from_utf8(bytes) {
        Ok(text) => PackedFile::Text(text),
        Err(error) => PackedFile::Bytes { base64: BASE64_STANDARD.encode(error.as_bytes()) },
    }
}

#[cfg(test)]
#[path = "github_tests.rs"]
mod tests;
