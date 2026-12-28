//! The mark "Checked by SalmOS": the maker of SalmOS looked at exactly this code of an app.
//!
//! It is a help and no duty. An app without it can be as good as any other, publishing never waits for it, and it
//! gives an app no rights: what an app may do is only up to the person.
//!
//! The mark belongs to a [`fingerprint`] of the files and to the place that they are from, never to a name or a
//! number of a version. So a changed file and a copy somewhere else have no mark, and neither does the next version.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::package::{Address, PackageSource};
use crate::skill::SKILL_FILE;

const SHORT_HASH: usize = 7;

/// An app that was checked, as it was then.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Check {
    /// The [`Address::id`] of the app.
    pub app: String,
    pub fingerprint: String,
    /// What the author called it. Only for people.
    pub version: String,
    pub at_ms: u64,
}

/// Gives the mark to an app, or takes it back.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CheckWish {
    /// An [`Address`].
    pub repo: String,
    pub fingerprint: String,
    pub version: String,
    pub is_checked: bool,
    /// The way to the server fills it in.
    #[serde(default)]
    pub at_ms: u64,
}

/// What a person sees about an app from a repository.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mark<'a> {
    Checked(&'a Check),
    /// Not these files, but others of the same app. This is the newest of them.
    Other(&'a Check),
    /// As with most apps.
    None,
}

/// Which files these are. Both texts are a SHA-256 in hex: of the manifest without a byte order mark, and of the
/// file that the app begins with, when that one is not in the manifest. The news of an app are not in it.
///
/// A skill has no manifest: there it is `SKILL.md`, and the list of all other files with the hash of each.
pub fn fingerprint(manifest: &str, entry: Option<&str>) -> String {
    entry.map_or_else(|| manifest.into(), |entry| format!("{manifest}.{entry}"))
}

/// The [`fingerprint`] of a skill, and the version that it has when its author gives it none. `files` has the hash of
/// each file, and `hash` makes the SHA-256 of a text in hex.
pub fn fingerprint_of_skill(
    files: &BTreeMap<String, String>,
    hash: impl Fn(&[u8]) -> String,
) -> (String, String) {
    let others = files.iter().filter(|(path, _)| *path != SKILL_FILE);
    let others: String = others.map(|(path, hash)| format!("{hash} {path}\n")).collect();
    let others = (!others.is_empty()).then(|| hash(others.as_bytes()));
    let head = files.get(SKILL_FILE).map(String::as_str).unwrap_or_default();
    let fingerprint = fingerprint(head, others.as_deref());
    let version = hash(fingerprint.as_bytes()).chars().take(SHORT_HASH).collect();
    (fingerprint, version)
}

/// Whether a text can be a [`fingerprint`].
pub fn is_fingerprint(text: &str) -> bool {
    let is_hash = |it: &str| it.len() == 64 && it.bytes().all(|it| it.is_ascii_hexdigit());
    text.split('.').count() <= 2 && text.split('.').all(is_hash)
}

/// `None` when the app is not from a repository. Nobody can mark those.
pub fn mark_of<'a>(checks: &'a [Check], source: &PackageSource) -> Option<Mark<'a>> {
    let PackageSource::Repo { repo, fingerprint, .. } = source else { return None };
    let id = Address::read(repo)?.id();
    let same_app = || checks.iter().filter(|check| check.app == id);
    let exact = same_app().find(|check| check.fingerprint == *fingerprint);
    let other = same_app().max_by_key(|check| check.at_ms);
    Some(exact.map(Mark::Checked).or(other.map(Mark::Other)).unwrap_or(Mark::None))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check(app: &str, fingerprint: &str, version: &str, at_ms: u64) -> Check {
        let [app, fingerprint, version] = [app, fingerprint, version].map(String::from);
        Check { app, fingerprint, version, at_ms }
    }

    fn from(repo: &str, fingerprint: &str) -> PackageSource {
        let (repo, fingerprint) = (repo.into(), fingerprint.into());
        PackageSource::Repo { repo, commit: "c".into(), is_fixed: false, fingerprint }
    }

    #[test]
    fn only_the_same_files_from_the_same_place_have_the_mark() {
        let checks = [check("ana/trips", "f1", "1", 1), check("ana/trips", "f2", "2", 2)];
        let mark = |repo: &str, files: &str| mark_of(&checks, &from(repo, files)).unwrap();
        assert_eq!(mark("Ana/Trips", "f1"), Mark::Checked(&checks[0]));
        assert_eq!(mark("ana/trips@beta", "f2"), Mark::Checked(&checks[1]));
        assert_eq!(mark("ana/trips", "f3"), Mark::Other(&checks[1]));
        assert_eq!(mark("ana/trips", ""), Mark::Other(&checks[1]));
        assert_eq!(mark("eve/trips", "f1"), Mark::None);
        assert_eq!(mark_of(&checks, &PackageSource::File { path: "trips.lua".into() }), None);
    }

    #[test]
    fn a_fingerprint_has_one_hash_or_two() {
        let hash = "0a".repeat(32);
        assert!(is_fingerprint(&fingerprint(&hash, None)));
        assert!(is_fingerprint(&fingerprint(&hash, Some(&hash))));
        for wrong in ["", "f1", &hash[1..], &format!("{hash}."), &format!("{hash}.{hash}.{hash}")] {
            assert!(!is_fingerprint(wrong), "{wrong}");
        }
    }
}
