//! The one format in which something of SalmOS goes from one computer to another: an app, a theme, a
//! workspace with its files, a skill, or the settings of a person.
//!
//! - In a repository it is a file `salmos.json`, with the other files beside it. One repository can have many of
//!   them, see [`Address`].
//! - On its own it is one file such as `trips.salmos`: the same JSON, with the text of the other files in
//!   `files`. So a link, a letter or a message to a friend can carry it, and any editor can show it.
//! - A plain Lua file or a plain theme is a package too, one without a version, see [`Package::of_file`]. So is a
//!   folder with a skill, see [`crate::skill`].
//!
//! ```json
//! {
//!   "id": "trips", "name": "Trips", "version": "1.2.0", "about": "Plans a trip and its costs",
//!   "kind": "app", "entry": "app.lua", "may": ["fs_write", "folder:trips", "site:api.weather.example"]
//! }
//! ```

mod address;
mod may;

use std::collections::BTreeMap;
use std::fmt;
use std::sync::Arc;

use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;

use crate::error::OsError;
use crate::foreign::Source;
use crate::skill::{SKILL_FILE, SkillHead, about_parts};
use crate::ui::IconName;
use crate::version::Version;
pub use address::{Address, Moment};
pub use may::May;

/// The name of the file in a repository.
pub const MANIFEST: &str = "salmos.json";
/// The ending of a package in one file.
pub const ENDING: &str = ".salmos";
/// The file beside the manifest with what is new, when [`Package::news`] doesn't say it.
pub const CHANGES: &str = "CHANGES.md";
/// The most that a file of a package may have. A compiled app needs far more than one in Lua.
pub const MAX_BYTES: u64 = 12 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Package {
    /// Safe as the name of a file, such as `trips`.
    pub id: String,
    /// For people.
    pub name: String,
    pub version: String,
    /// What it is good for, in one line.
    #[serde(default)]
    pub about: String,
    /// What is new in this version, in the words of the author.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub news: String,
    #[serde(default)]
    pub kind: PackageKind,
    /// The picture beside its name in lists. An app says it itself too, but a list has only this.
    #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "known_icon")]
    pub icon: Option<IconName>,
    /// The file that it begins with: `app.lua` or `theme.json` when the author doesn't say it.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub entry: String,
    /// The first SalmOS that can use it, such as `0.7`. Empty when the author doesn't say it. See [`Package::fits`].
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub needs: String,
    /// The most that the app may ever do. The person sees it before they install it.
    #[serde(default, skip_serializing_if = "May::is_nothing")]
    pub may: May,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
    /// What the app remembers at first, so that a document can come with the app that shows it: some fields
    /// of its model, see [`crate::App::remembers`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data: Option<Value>,
    /// The other files, by their path. In a repository, `entry` and [`CHANGES`] can be beside the manifest
    /// instead, and whoever reads it puts them here.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub files: BTreeMap<String, PackedFile>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PackageKind {
    #[default]
    App,
    Theme,
    /// A workspace: its windows with their apps and data, and its files.
    Space,
    /// The settings of a person and what they have installed, for a new computer. Never with a key.
    Settings,
    /// What an agent has to know for one kind of work, see [`crate::skill`].
    Skill,
}

impl PackageKind {
    /// The usual name of the file that it begins with. The others have none.
    pub fn usual_entry(self) -> &'static str {
        match self {
            PackageKind::App => "app.lua",
            PackageKind::Theme => "theme.json",
            PackageKind::Skill => SKILL_FILE,
            PackageKind::Space | PackageKind::Settings => "",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum PackedFile {
    Text(String),
    Bytes { base64: String },
}

/// What the drawer knows about an app that came as a package.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Installed {
    /// Those of the package. The drawer can have another id for the app.
    pub id: String,
    pub version: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub about: String,
    pub source: PackageSource,
    /// The SalmOS that the package needs, so that it still says it when it goes on to somebody else.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub needs: String,
    /// What the author asked for. The person can have given it less.
    #[serde(default, skip_serializing_if = "May::is_nothing")]
    pub asks: May,
    /// The person or their agent changed the code since then. An update would take that away.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub is_changed: bool,
    /// The version that the person doesn't want.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub skipped: String,
}

impl Installed {
    /// Whether a package from there takes its place: it is another version of the same app. When somebody changed
    /// this one, it stays beside the other.
    pub fn gives_way_to(&self, source: &PackageSource) -> bool {
        !self.is_changed && self.source.is_same_app(source)
    }
}

/// Where a package is from. Its updates come from there too.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "from", rename_all = "snake_case")]
pub enum PackageSource {
    /// A repository on GitHub: its [`Address`], and the commit that the person saw.
    Repo {
        repo: String,
        commit: String,
        /// The address names a tag or a commit, so there are no updates.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        is_fixed: bool,
        /// Of exactly the files that the person saw, see [`crate::checks::fingerprint`]. Empty for what SalmOS
        /// 0.5.0 and before got.
        #[serde(default, skip_serializing_if = "String::is_empty")]
        fingerprint: String,
    },
    Link {
        address: String,
        /// Where it really is, such as `a.example`. A link can look like another one, or lead on.
        site: String,
    },
    /// A file in the workspace.
    File { path: String },
    /// Somebody sent it, see [`crate::people`].
    Person { handle: String },
}

impl PackageSource {
    /// The mark for everything that comes from there.
    pub fn mark(&self) -> Source {
        match self {
            PackageSource::Repo { repo, .. } => {
                let place = Address::read(repo).map_or_else(|| repo.clone(), |it| it.place());
                Source::Page { site: format!("github.com/{place}") }
            }
            PackageSource::Link { site, .. } => Source::Page { site: site.clone() },
            PackageSource::File { path } => Source::File { path: path.clone() },
            PackageSource::Person { handle } => Source::Guest { name: format!("@{handle}") },
        }
    }

    /// A web page about it, for the Browser.
    pub fn page(&self) -> Option<String> {
        match self {
            PackageSource::Repo { repo, commit, .. } => Some(Address::read(repo)?.page(commit)),
            PackageSource::Link { address, .. } if address.contains("://") => Some(address.clone()),
            PackageSource::Link { address, .. } => Some(format!("https://{address}")),
            PackageSource::File { .. } | PackageSource::Person { .. } => None,
        }
    }

    /// What a [`PackageReader`] takes to look there again. Files, friends and a fixed version don't have news by
    /// themselves.
    pub fn address(&self) -> Option<&str> {
        match self {
            PackageSource::Repo { is_fixed: true, .. } => None,
            PackageSource::Repo { repo, .. } => Some(repo),
            PackageSource::Link { address, .. } => Some(address),
            PackageSource::File { .. } | PackageSource::Person { .. } => None,
        }
    }

    /// Whether both lead to the same app, also when it is another version of it.
    pub fn is_same_app(&self, other: &PackageSource) -> bool {
        match (self, other) {
            (PackageSource::Repo { repo: one, .. }, PackageSource::Repo { repo: other, .. }) => {
                let id = |repo: &str| Address::read(repo).map(|it| it.id());
                id(one).is_some() && id(one) == id(other)
            }
            (
                PackageSource::Link { address: one, .. },
                PackageSource::Link { address: other, .. },
            ) => one == other,
            _ => false,
        }
    }
}

/// Such as `github.com/ana/trips`, `a.example`, `got/trips.salmos` or `@ana`.
impl fmt::Display for PackageSource {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PackageSource::Repo { repo, .. } => write!(f, "github.com/{repo}"),
            PackageSource::Link { site, .. } => write!(f, "{site}"),
            PackageSource::File { path } => write!(f, "{path}"),
            PackageSource::Person { handle } => write!(f, "@{handle}"),
        }
    }
}

/// A newer SalmOS can have more icons. That is no reason to refuse the package.
fn known_icon<'de, D: Deserializer<'de>>(icon: D) -> Result<Option<IconName>, D::Error> {
    Ok(serde_json::from_value(Value::deserialize(icon)?).ok())
}

/// Gets a package from an [`Address`] or from a link, with all of its files. May take as long as it needs.
/// What comes back is somebody else's, and nothing in it ran.
pub type PackageReader =
    Arc<dyn Fn(&str) -> Result<(Package, PackageSource), OsError> + Send + Sync>;

impl Package {
    /// Reads `salmos.json` or a `.salmos` file, and refuses what could do harm by its name alone.
    ///
    /// It takes one that needs a later SalmOS too, because the server and an author have to read those. Whoever
    /// uses what is in it asks [`Package::fits`].
    pub fn read(text: &str) -> Result<Package, OsError> {
        let text = text.trim_start_matches('\u{feff}');
        match serde_json::from_str::<Package>(text) {
            Ok(package) => package.checked(),
            // What this SalmOS can't read may be only new, such as another kind of package.
            Err(error) => {
                let fields: Value = serde_json::from_str(text)?;
                newer_than_own(fields["needs"].as_str().unwrap_or_default())?;
                Err(error.into())
            }
        }
    }

    /// Whether this SalmOS is new enough for it. Without `needs`, nobody knows before it is tried.
    pub fn fits(&self) -> Result<(), OsError> {
        newer_than_own(&self.needs)
    }

    /// The same for a package that did not come as a file.
    pub fn checked(self) -> Result<Package, OsError> {
        let mut package = self;
        let is_id = |id: &str| id.chars().all(|it| it.is_ascii_alphanumeric() || "-_".contains(it));
        if package.name.trim().is_empty() || package.version.trim().is_empty() {
            return Err(OsError::Invalid("a package needs a `name` and a `version`".into()));
        }
        if package.id.is_empty() || !is_id(&package.id) {
            let problem = format!("`{}` is no id for a package. Use a-z, 0-9 and -", package.id);
            return Err(OsError::Invalid(problem));
        }
        if !package.needs.is_empty()
            && let Err(error) = package.needs.parse::<Version>()
        {
            return Err(OsError::Invalid(format!("`needs`: {}", error.reason())));
        }
        if package.entry.is_empty() {
            package.entry = package.kind.usual_entry().into();
        }
        let entry = Some(&package.entry).filter(|entry| !entry.is_empty());
        match package.files.keys().chain(entry).find(|path| !is_inside(path)) {
            Some(path) => {
                Err(OsError::Invalid(format!("`{path}` is no path inside of the package")))
            }
            None => Ok(package),
        }
    }

    /// Reads any file that somebody shares: a package, or only the Lua code of an app or the JSON of a
    /// theme. Those two have no version, and say nothing about themselves before somebody loads them. The text of
    /// a skill is a package too. `name` is the name of the file.
    pub fn of_file(name: &str, text: &str) -> Result<Package, OsError> {
        let text = text.trim_start_matches('\u{feff}');
        if name.ends_with(".md") || SkillHead::read(text).is_ok() {
            let files = [(SKILL_FILE.to_string(), PackedFile::Text(text.into()))].into();
            return Package::of_skill("", files);
        }
        let mut kind = PackageKind::App;
        if text.trim_start().starts_with('{') {
            let fields: Value = serde_json::from_str(text)?;
            // Every theme is like another one.
            if fields.get("like").is_none() {
                return Package::read(text);
            }
            kind = PackageKind::Theme;
        }
        let entry = kind.usual_entry();
        let name = name.rsplit('/').next().unwrap_or(name);
        let name = name.rsplit_once('.').map_or(name, |(name, _)| name);
        let files = [(entry.to_string(), PackedFile::Text(text.into()))].into();
        Ok(Package { name: name.into(), kind, entry: entry.into(), files, ..Package::default() })
    }

    /// The package as the text of one file, which people can read in an editor.
    pub fn to_file(&self) -> Result<String, OsError> {
        Ok(serde_json::to_string_pretty(self)? + "\n")
    }

    /// What it does, for a card.
    pub fn short_about(&self) -> &str {
        if self.kind == PackageKind::Skill { about_parts(&self.about).0 } else { &self.about }
    }

    /// Whether it is more than a plain file, see [`Package::of_file`].
    pub fn has_manifest(&self) -> bool {
        !self.version.is_empty()
    }

    /// The text that it begins with: the code of an app, or a theme.
    pub fn code(&self) -> Option<&str> {
        // Some editors on Windows begin a file with this letter that nobody sees.
        self.text(&self.entry).map(|text| text.trim_start_matches('\u{feff}'))
    }

    /// The package without its files and its data, for a list.
    pub fn manifest(&self) -> Package {
        Package { files: BTreeMap::new(), data: None, ..self.clone() }
    }

    pub fn text(&self, path: &str) -> Option<&str> {
        match self.files.get(path)? {
            PackedFile::Text(text) => Some(text),
            PackedFile::Bytes { .. } => None,
        }
    }
}

/// An error when `needs` is a later version than this one.
fn newer_than_own(needs: &str) -> Result<(), OsError> {
    match needs.parse::<Version>() {
        Ok(needs) if needs > Version::own() => Err(OsError::NeedsNewer(needs)),
        _ => Ok(()),
    }
}

/// The part of [`CHANGES`] about the newest version, which is below the first `## `. Without such titles, it is all of it.
pub fn newest(changes: &str) -> String {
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

/// Whether a path stays in its folder, on every system.
pub fn is_inside(path: &str) -> bool {
    let is_name = |part: &str| !part.is_empty() && part != "." && part != "..";
    path.split('/').all(is_name) && !path.contains(['\\', ':', '\0'])
}

/// The path of a file as a part of a web address, where a space and most other letters are written as numbers.
pub fn in_web_address(path: &str) -> String {
    let plain = |byte: u8| byte.is_ascii_alphanumeric() || b"/-_.~".contains(&byte);
    let one =
        |byte: u8| if plain(byte) { char::from(byte).to_string() } else { format!("%{byte:02X}") };
    path.bytes().map(one).collect()
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_package_is_one_text() {
        let text = r#"{ "id": "trips", "name": "Trips", "version": "1", "entry": "app.lua",
            "files": { "app.lua": "app = {}", "img/a.png": { "base64": "AAAA" } } }"#;
        let package = Package::read(text).unwrap();
        assert_eq!((package.text("app.lua"), package.text("img/a.png")), (Some("app = {}"), None));
        assert_eq!(package.kind, PackageKind::App);
        assert_eq!(Package::read(&json!(package).to_string()).unwrap(), package);
        assert!(package.manifest().files.is_empty());
    }

    #[test]
    fn a_plain_file_is_a_package_without_a_version() {
        let app = Package::of_file("got/water.lua", "\u{feff}app = {}").unwrap();
        assert_eq!((app.name.as_str(), app.code()), ("water", Some("app = {}")));
        assert!(app.kind == PackageKind::App && !app.has_manifest());
        let theme = Package::of_file("ocean.json", r#" { "like": "win95" }"#).unwrap();
        assert!(theme.kind == PackageKind::Theme && theme.code().is_some());
        let package = r#"{ "id": "trips", "name": "Trips", "version": "1" }"#;
        assert!(Package::of_file("x.salmos", package).unwrap().has_manifest());
        for wrong in ["{", "{}", r#"{ "id": "trips", "name": "Trips", "version": "" }"#] {
            assert!(Package::of_file("x.salmos", wrong).is_err(), "{wrong}");
        }
    }

    #[test]
    fn a_package_can_need_a_later_salmos() {
        let read = |field: &str| {
            Package::read(&format!(
                r#"{{ "id": "trips", "name": "Trips", "version": "1", {field} }}"#
            ))
        };
        let own = format!(r#""needs": "{}""#, Version::own());
        for fits in [r#""about": """#, r#""needs": """#, r#""needs": "0.6""#, &own] {
            assert_eq!(read(fits).unwrap().fits(), Ok(()), "{fits}");
        }
        let later = read(r#""needs": "99.1", "new_field": 1"#).unwrap();
        let error = later.fits().unwrap_err();
        assert!(error.to_string().contains("needs SalmOS 99.1.0 or newer"), "{error}");
        // Also when nobody here can read it. Without `needs`, or with an old one, it is a mistake.
        assert_eq!(read(r#""needs": "99.1", "kind": "robot""#).unwrap_err(), error);
        for wrong in [r#""kind": "robot""#, r#""needs": "0.6", "kind": "robot""#] {
            let error = read(wrong).unwrap_err().to_string();
            assert!(error.contains("robot"), "{error}");
        }
        let error = read(r#""needs": "the newest""#).unwrap_err().to_string();
        assert!(error.contains("`needs`: `the newest` is not a version"), "{error}");
    }

    #[test]
    fn a_package_keeps_to_its_own_folder() {
        let package = |id: &str, entry: &str, file: &str| {
            let files = json!({ file: "x" });
            let package = json!({
                "id": id, "name": "x", "version": "1", "entry": entry, "files": files,
            });
            Package::read(&package.to_string())
        };
        assert!(package("a-b_2", "app.lua", "a/b.txt").is_ok() && package("a", "", "b").is_ok());
        for (id, entry, file) in [
            ("", "a", "a"),
            ("../a", "a", "a"),
            ("a", "../a", "a"),
            ("a", "a", "a/../../b"),
            ("a", "a", "/etc/passwd"),
            ("a", "a", "C:\\x"),
            ("a", "a", "a//b"),
        ] {
            assert!(package(id, entry, file).is_err(), "{id} {entry} {file}");
        }
    }
}
