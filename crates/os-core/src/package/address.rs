//! Where a package is on GitHub. Many can share one repository, each in a folder of its own.
//!
//! | Address | Which package |
//! | :-- | :-- |
//! | `ana/trips` | The one that `salmos.json` at the top describes, from the main branch |
//! | `ana/apps/trips` | The same for a folder |
//! | `ana/skills/report` | A folder with a `SKILL.md`, see [`crate::skill`] |
//! | `ana/apps/trips.salmos` | One file, see [`Package::of_file`]. `.lua` and `.json` work too |
//! | `ana/apps/trips@beta` | From a branch. Its updates come from there |
//! | `ana/apps/trips@trips-1.2` | From a tag or a commit. It stays at exactly that |
//!
//! All of it are the words of strangers, and they get into addresses of the web. So only letters that mean
//! nothing there are allowed, and [`Address`] is the only place that reads them.
//!
//! [`Package::of_file`]: super::Package::of_file

use std::fmt;

use super::{ENDING, MANIFEST};
use crate::online::GITHUB;
use crate::skill::SKILL_FILE;

/// Longer than any that people write.
const MAX_LENGTH: usize = 300;
/// The length of the whole name of a commit.
const COMMIT: usize = 40;
/// The fewest letters of a commit that people write, as `git` shows them.
const SHORT_COMMIT: usize = 7;
/// What is a package on its own, and no folder with one.
const FILES: [&str; 3] = [ENDING, ".lua", ".json"];
/// Either of them makes a folder a package, so a link to one stands for its folder.
const HEADS: [&str; 2] = [MANIFEST, SKILL_FILE];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Address {
    /// Such as `ana/apps`.
    pub repo: String,
    /// The folder or the file in it. Empty for the top.
    pub path: String,
    /// A branch, a tag or a commit. Empty for the main branch.
    pub version: String,
}

/// What an address leads to now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Moment {
    pub commit: String,
    /// The address names a tag or a commit, so there is never a newer version.
    pub is_fixed: bool,
}

impl Address {
    /// Reads the ways in which people write one, also the link to the page of a folder. `None` when it is
    /// something else, such as a link to another website.
    pub fn read(words: &str) -> Option<Address> {
        let words = words.trim();
        let rest = words.strip_prefix("https://").unwrap_or(words);
        let rest = rest.strip_prefix("www.").unwrap_or(rest);
        let on_github = rest.strip_prefix("github.com/");
        if words.len() > MAX_LENGTH || rest.len() < words.len() && on_github.is_none() {
            return None;
        }
        let rest = on_github.unwrap_or(rest);
        let (place, version) = rest.split_once('@').unwrap_or((rest, ""));
        if rest.contains('@') && !is_version(version) {
            return None;
        }
        let mut parts: Vec<&str> = place.trim_end_matches('/').split('/').collect();
        let mut version = version.to_string();
        // The page of a folder says its branch before the folder. One with a `/` in its name can't be told
        // from a folder there, so people have to write it behind an `@`.
        if on_github.is_some()
            && let [_, _, kind @ ("tree" | "blob" | "raw"), branch, ..] = parts.as_slice()
        {
            // The page of any other file is a link to that file.
            let is_package = *kind == "tree" || parts.last().is_some_and(|it| HEADS.contains(it));
            if !is_package || !version.is_empty() {
                return None;
            }
            version = (*branch).into();
            parts.drain(2..4);
        }
        if parts.len() > 2 && parts.last().is_some_and(|it| HEADS.contains(it)) {
            parts.pop();
        }
        let [owner, name, path @ ..] = parts.as_slice() else { return None };
        let name = name.strip_suffix(".git").unwrap_or(name);
        // `a.example/water.lua` is a website. The name of an owner has no dot.
        let is_right = is_name(owner)
            && !owner.contains('.')
            && is_name(name)
            && path.iter().all(|part| is_name(part))
            && (version.is_empty() || is_version(&version));
        is_right.then(|| Address { repo: format!("{owner}/{name}"), path: path.join("/"), version })
    }

    pub fn owner(&self) -> &str {
        self.repo.split('/').next().unwrap_or_default()
    }

    /// The name of the app itself, whatever its version. GitHub makes no difference between small and capital
    /// letters, and no repository should have two folders that only differ in them.
    pub fn id(&self) -> String {
        self.place().to_lowercase()
    }

    /// Without the version, such as `ana/apps/trips`.
    pub fn place(&self) -> String {
        if self.path.is_empty() {
            self.repo.clone()
        } else {
            format!("{}/{}", self.repo, self.path)
        }
    }

    /// Whether the package is one file, and no folder.
    pub fn is_file(&self) -> bool {
        FILES.iter().any(|ending| self.path.ends_with(ending))
    }

    /// The path of the file that says what the package is.
    pub fn manifest(&self) -> String {
        if self.is_file() { self.path.clone() } else { self.beside(MANIFEST) }
    }

    /// The path of another file of the package.
    pub fn beside(&self, file: &str) -> String {
        let folder = match self.path.rsplit_once('/') {
            Some((folder, _)) if self.is_file() => folder,
            None if self.is_file() => "",
            _ => &self.path,
        };
        if folder.is_empty() { file.into() } else { format!("{folder}/{file}") }
    }

    /// The page about exactly this version, for people.
    pub fn page(&self, commit: &str) -> String {
        let (repo, path) = (&self.repo, &self.path);
        let kind = if self.is_file() { "blob" } else { "tree" };
        let slash = if path.is_empty() { "" } else { "/" };
        format!("{GITHUB}{repo}/{kind}/{commit}{slash}{path}")
    }

    /// What `git` asks first, see [`Address::find`].
    pub fn refs(&self) -> String {
        format!("{}.git/info/refs?service=git-upload-pack", self.repo)
    }

    /// Finds the version in the list of all branches and tags. A commit is only found when one of them is at
    /// it. Requests to merge are in the list too, but not from the owner of the repository, so they never count.
    ///
    /// Like for `git`, a tag comes before a branch with the same name.
    pub fn find(&self, refs: &str) -> Option<Moment> {
        let version = &self.version;
        let commit_of = |wanted: &dyn Fn(&str, &str) -> bool| {
            // The end of the list may be missing, so a line without an end can be half a name.
            let lines = refs.split_inclusive('\n').filter_map(|line| line.strip_suffix('\n'));
            let mut lines = lines.filter_map(|line| {
                let (before, name) = line.split('\0').next()?.rsplit_once(' ')?;
                let commit = before.get(before.len().checked_sub(COMMIT)?..)?;
                is_commit(commit).then_some((commit, name))
            });
            lines.find(|(commit, name)| wanted(commit, name)).map(|(commit, _)| commit.to_string())
        };
        let named = |name: String| commit_of(&|_, known| known == name);
        if version.is_empty() {
            return named("HEAD".into()).map(|commit| Moment { commit, is_fixed: false });
        }
        if is_commit(version) {
            let is_at = |commit: &str, name: &str| {
                let is_own = name.starts_with("refs/heads/") || name.starts_with("refs/tags/");
                is_own && commit.eq_ignore_ascii_case(version)
            };
            return commit_of(&is_at).map(|commit| Moment { commit, is_fixed: true });
        }
        // A tag with a text of its own has a second line, with the commit.
        let tag = named(format!("refs/tags/{version}^{{}}"));
        let tag = tag.or_else(|| named(format!("refs/tags/{version}")));
        match tag {
            Some(commit) => Some(Moment { commit, is_fixed: true }),
            None => named(format!("refs/heads/{version}"))
                .map(|commit| Moment { commit, is_fixed: false }),
        }
    }

    /// Whether the version can be a commit, or the beginning of one.
    pub fn may_be_commit(&self) -> bool {
        self.version.len() >= SHORT_COMMIT && is_hex(&self.version)
    }

    pub fn has_whole_commit(&self) -> bool {
        is_commit(&self.version)
    }
}

/// Such as `ana/apps/trips@beta`, which [`Address::read`] reads again.
impl fmt::Display for Address {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let at = if self.version.is_empty() { "" } else { "@" };
        write!(f, "{}{at}{}", self.place(), self.version)
    }
}

fn is_hex(text: &str) -> bool {
    text.len() <= COMMIT && text.bytes().all(|it| it.is_ascii_hexdigit())
}

fn is_commit(text: &str) -> bool {
    text.len() == COMMIT && is_hex(text)
}

/// A part of a path. Without a dot at the beginning, it is never `..`, and nothing hidden.
fn is_name(name: &str) -> bool {
    let is_letter = |it: char| it.is_ascii_alphanumeric() || "-_.".contains(it);
    !name.is_empty() && !name.starts_with('.') && name.chars().all(is_letter)
}

/// Branches and tags can have a `/`, but each part follows the same rules, and some more from `git`.
fn is_version(version: &str) -> bool {
    let is_part = |part: &str| is_name(&part.replace(['+', '@'], "_")) && !part.ends_with('.');
    !version.starts_with('-') && version.split('/').all(is_part) && !version.contains("..")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(words: &str) -> Option<String> {
        Address::read(words).map(|it| it.to_string())
    }

    #[test]
    fn people_write_a_repository_in_several_ways() {
        for words in [
            " ana/trips ",
            "github.com/ana/trips/",
            "https://github.com/ana/trips",
            "https://www.github.com/ana/trips.git",
            "ana/trips/salmos.json",
        ] {
            assert_eq!(read(words).as_deref(), Some("ana/trips"), "{words}");
        }
        for (words, expected) in [
            ("ana/apps/trips/", "ana/apps/trips"),
            ("github.com/ana/apps/a/b@v1", "ana/apps/a/b@v1"),
            ("ana/apps/trips@feature/new+x", "ana/apps/trips@feature/new+x"),
            ("ana/apps/trips@@kit/trips@1.0", "ana/apps/trips@@kit/trips@1.0"),
            ("https://github.com/ana/apps/tree/main/a/trips", "ana/apps/a/trips@main"),
            ("https://github.com/ana/apps/tree/v1.0", "ana/apps@v1.0"),
            ("https://github.com/ana/apps/blob/main/trips/salmos.json", "ana/apps/trips@main"),
            ("https://github.com/ana/skills/blob/main/a/pdf/SKILL.md", "ana/skills/a/pdf@main"),
            ("ana/skills/pdf/SKILL.md", "ana/skills/pdf"),
            ("ana/apps/tree/oak", "ana/apps/tree/oak"),
            ("ana/apps/trips.salmos@main", "ana/apps/trips.salmos@main"),
        ] {
            assert_eq!(read(words).as_deref(), Some(expected), "{words}");
            assert_eq!(read(expected).as_deref(), Some(expected));
        }
    }

    #[test]
    fn what_could_lead_somewhere_else_is_no_address() {
        for words in [
            "trips",
            "a.example/water.lua",
            "a.example/b/c",
            "https://a.example/b",
            "https://ana/trips",
            "https://github.com/ana/trips/blob/main/app.lua",
            "ana/..",
            "ana/apps/..",
            "ana/apps/../../eve/apps",
            "ana/apps/.git/x",
            "ana/apps//x",
            "ana/apps/a b",
            "ana/apps/a%2e%2e",
            "ana/apps/a\\b",
            "ana/apps/ñ",
            "ana/trips?x",
            "ana/trips#x",
            "ana/trips@",
            "ana/trips@/v1",
            "ana/trips@v1/",
            "ana/trips@a..b",
            "ana/trips@a//b",
            "ana/trips@-x",
            "ana/trips@.x",
            "ana/trips@a b",
            "ana/trips@a?b",
            "ana/trips@v1^{}",
            "ana/trips@main~1",
            "/trips",
        ] {
            assert_eq!(read(words), None, "{words}");
        }
        assert_eq!(read(&format!("ana/{}", "a".repeat(400))), None);
    }

    #[test]
    fn the_files_of_a_package_are_beside_each_other() {
        let paths = |words: &str| {
            let address = Address::read(words).unwrap();
            [address.manifest(), address.beside("app.lua")]
        };
        assert_eq!(paths("ana/trips"), ["salmos.json", "app.lua"]);
        assert_eq!(paths("ana/apps/a/trips"), ["a/trips/salmos.json", "a/trips/app.lua"]);
        assert_eq!(paths("ana/apps/a/trips.salmos"), ["a/trips.salmos", "a/app.lua"]);
        assert_eq!(paths("ana/apps/trips.salmos"), ["trips.salmos", "app.lua"]);
        let page = |words: &str| Address::read(words).unwrap().page("c1");
        assert_eq!(page("ana/apps/trips@v1"), "https://github.com/ana/apps/tree/c1/trips");
        assert_eq!(page("ana/apps/t.lua"), "https://github.com/ana/apps/blob/c1/t.lua");
        assert_eq!(page("ana/trips"), "https://github.com/ana/trips/tree/c1");
    }

    #[test]
    fn versions_are_one_app_and_folders_are_several() {
        let id = |words: &str| Address::read(words).unwrap().id();
        assert_eq!(id("Ana/Apps/Trips@v1"), id("ana/apps/trips"));
        assert_ne!(id("ana/apps/trips"), id("ana/apps/water"));
        assert_ne!(id("ana/apps"), id("ana/apps/trips"));
    }

    #[test]
    fn a_version_is_a_tag_a_branch_or_a_commit() {
        let commit = |letter: char| letter.to_string().repeat(40);
        let mut refs =
            format!("001e# service=git-upload-pack\n00000153{} HEAD\0caps\n", commit('a'));
        for (letter, name) in [
            ('a', "refs/heads/main"),
            ('b', "refs/heads/feature/new"),
            ('c', "refs/heads/both"),
            ('d', "refs/pull/1/head"),
            ('e', "refs/tags/both"),
            ('f', "refs/tags/v1"),
            ('1', "refs/tags/v1^{}"),
        ] {
            refs += &format!("003f{} {name}\n", commit(letter));
        }
        // The rest of the list didn't arrive.
        refs += &format!("003f{} refs/heads/half", commit('2'));
        let find = |version: &str| {
            let address = Address::read(&format!("ana/apps/trips@{version}")).unwrap();
            address.find(&refs).map(|it| (it.commit.chars().next().unwrap(), it.is_fixed))
        };
        assert_eq!(find("feature/new"), Some(('b', false)));
        assert_eq!(find("both"), Some(('e', true)));
        assert_eq!(find("v1"), Some(('1', true)));
        assert_eq!(find(&commit('b')), Some(('b', true)));
        // Anybody can ask to merge something, so its commit is not a version of this repository.
        assert_eq!((find(&commit('d')), find("pull/1/head"), find("1/head")), (None, None, None));
        assert_eq!(
            (find("half"), find("new"), find("HEAD"), find("bbbbbbb")),
            (None, None, None, None)
        );
        let main = Address::read("ana/apps/trips").unwrap();
        assert_eq!(main.find(&refs).unwrap(), Moment { commit: commit('a'), is_fixed: false });
        for wrong in ["", "001e# service=git-upload-pack\n0000", "é HEAD\0\n", "short HEAD\0\n"] {
            assert_eq!(main.find(wrong), None, "{wrong}");
        }
    }
}
