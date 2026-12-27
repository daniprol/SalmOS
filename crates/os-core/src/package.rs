//! The one format in which something of SalmOS goes from one computer to another: an app, a theme, a
//! workspace with its files, or the settings of a person.
//!
//! - In a repository it is a file `salmos.json`, with the other files beside it.
//! - On its own it is one file such as `trips.salmos`: the same JSON, with the text of the other files in
//!   `files`. So a link, a letter or a message to a friend can carry it, and any editor can show it.
//!
//! ```json
//! {
//!   "id": "trips", "name": "Trips", "version": "1.2.0", "about": "Plans a trip and its costs",
//!   "kind": "app", "entry": "app.lua", "may": ["fs_write", "folder:trips", "site:api.weather.example"]
//! }
//! ```

use std::collections::BTreeMap;
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::app::{App, Capability};
use crate::error::OsError;

/// The name of the file in a repository.
pub const MANIFEST: &str = "salmos.json";
/// The ending of a package in one file.
pub const ENDING: &str = ".salmos";

const FOLDER: &str = "folder:";
const SITE: &str = "site:";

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
    #[serde(default)]
    pub kind: PackageKind,
    /// The file that it begins with, such as `app.lua`, `app.wasm` or `theme.json`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub entry: String,
    /// The most that the app may ever do. The person sees it before they install it.
    #[serde(default, skip_serializing_if = "May::is_nothing")]
    pub may: May,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
    /// The model that the app starts with, so that a document can come with the app that shows it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data: Option<Value>,
    /// The other files, by their path. In a repository they are not here but beside the manifest.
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
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum PackedFile {
    Text(String),
    Bytes { base64: String },
}

/// Where a package is from. Its updates come from there too.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "from", rename_all = "snake_case")]
pub enum PackageSource {
    /// A repository on GitHub, such as `ana/trips`, and the commit that the person saw.
    Repo {
        repo: String,
        commit: String,
    },
    Link {
        address: String,
    },
    /// A file in the workspace.
    File {
        path: String,
    },
    /// Somebody sent it, see [`crate::people`].
    Person {
        handle: String,
    },
}

/// Gets a package from `owner/repo` or from a link, with all of its files. May take as long as it needs.
/// What comes back is somebody else's, and nothing in it ran.
pub type PackageReader =
    Arc<dyn Fn(&str) -> Result<(Package, PackageSource), OsError> + Send + Sync>;

impl Package {
    /// Reads `salmos.json` or a `.salmos` file, and refuses what could do harm by its name alone.
    pub fn read(text: &str) -> Result<Package, OsError> {
        let package: Package = serde_json::from_str(text.trim_start_matches('\u{feff}'))?;
        let is_id = |id: &str| id.chars().all(|it| it.is_ascii_alphanumeric() || "-_".contains(it));
        if package.id.is_empty() || !is_id(&package.id) {
            let problem = format!("`{}` is no id for a package. Use a-z, 0-9 and -", package.id);
            return Err(OsError::Invalid(problem));
        }
        let entry = Some(&package.entry).filter(|entry| !entry.is_empty());
        match package.files.keys().chain(entry).find(|path| !is_inside(path)) {
            Some(path) => {
                Err(OsError::Invalid(format!("`{path}` is no path inside of the package")))
            }
            None => Ok(package),
        }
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

/// Whether a path stays in its folder, on every system.
fn is_inside(path: &str) -> bool {
    let is_name = |part: &str| !part.is_empty() && part != "." && part != "..";
    path.split('/').all(is_name) && !path.contains(['\\', ':', '\0'])
}

/// What an app may do. No code of the app and no patch can add to it.
///
/// As a list of words it is the same everywhere: in the first line of a Lua app (`-- may: fs_read, folder:notes`),
/// in `salmos.json`, and on the screen before the person says yes.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(try_from = "Vec<String>", into = "Vec<String>")]
pub struct May {
    pub capabilities: Vec<Capability>,
    /// The tools of outside services, such as `github.list_issues`.
    pub services: Vec<String>,
    /// The only folders of the workspace that it can use. Without any, it is the whole workspace.
    pub folders: Vec<String>,
    /// The websites that it can get data from, such as `api.weather.example`. Without any, it is none.
    pub sites: Vec<String>,
}

impl May {
    pub fn of(app: &dyn App) -> Self {
        May {
            capabilities: app.capabilities(),
            services: app.services(),
            folders: app.folders(),
            sites: app.sites(),
        }
    }

    pub fn is_nothing(&self) -> bool {
        *self == May::default()
    }

    /// Whether all of it is in `other` too.
    pub fn is_in(&self, other: &May) -> bool {
        let are_folders_in = match (&self.folders[..], &other.folders[..]) {
            (_, []) => true,
            ([], _) => false,
            (own, others) => own.iter().all(|it| others.iter().any(|other| is_under(it, other))),
        };
        self.capabilities.iter().all(|it| other.capabilities.contains(it))
            && self.services.iter().all(|it| other.services.contains(it))
            && self.sites.iter().all(|it| other.sites.contains(it))
            && are_folders_in
    }

    /// What is in both of them.
    pub fn limited_to(&self, most: &May) -> May {
        let both = |own: &[String], others: &[String]| -> Vec<String> {
            own.iter().filter(|it| others.contains(it)).cloned().collect()
        };
        let folders = match (&self.folders[..], &most.folders[..]) {
            (own, []) => own.to_vec(),
            ([], others) => others.to_vec(),
            (own, others) => {
                let inside: Vec<String> = own
                    .iter()
                    .filter(|it| others.iter().any(|o| is_under(it, o)))
                    .cloned()
                    .collect();
                // An empty list would be all folders.
                if inside.is_empty() { others.to_vec() } else { inside }
            }
        };
        let capabilities = self.capabilities.iter().copied();
        May {
            capabilities: capabilities.filter(|it| most.capabilities.contains(it)).collect(),
            services: both(&self.services, &most.services),
            folders,
            sites: both(&self.sites, &most.sites),
        }
    }

    /// The words that SalmOS doesn't know are left out, because they allow nothing.
    pub fn from_words<'a>(words: impl IntoIterator<Item = &'a str>) -> May {
        let mut may = May::default();
        for word in words {
            // A word that means nothing here is no reason to give up on the others.
            let _ = may.add(word.trim());
        }
        may
    }

    pub fn words(&self) -> Vec<String> {
        let capabilities = self.capabilities.iter().map(|it| it.name());
        let folders = self.folders.iter().map(|it| format!("{FOLDER}{it}"));
        let sites = self.sites.iter().map(|it| format!("{SITE}{it}"));
        capabilities.chain(self.services.iter().cloned()).chain(folders).chain(sites).collect()
    }

    fn add(&mut self, word: &str) -> Result<(), String> {
        if let Some(folder) = word.strip_prefix(FOLDER) {
            let folder = folder.trim_end_matches('/');
            if !is_inside(folder) {
                return Err(format!("`{folder}` is no folder of the workspace"));
            }
            self.folders.push(folder.into());
        } else if let Some(site) = word.strip_prefix(SITE) {
            self.sites.push(site.to_lowercase());
        } else if let Ok(capability) = serde_json::from_value(Value::String(word.into())) {
            self.capabilities.push(capability);
        } else if word.contains('.') {
            self.services.push(word.into());
        } else {
            return Err(format!("this SalmOS doesn't know `{word}`. A newer one may"));
        }
        Ok(())
    }
}

/// Whether a folder is `other` or somewhere in it.
fn is_under(folder: &str, other: &str) -> bool {
    folder.strip_prefix(other).is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
}

/// A manifest with an unknown word is refused: the app would not work, and nobody would know why.
impl TryFrom<Vec<String>> for May {
    type Error = String;

    fn try_from(words: Vec<String>) -> Result<May, String> {
        let mut may = May::default();
        words.iter().try_for_each(|word| may.add(word))?;
        Ok(may)
    }
}

impl From<May> for Vec<String> {
    fn from(may: May) -> Vec<String> {
        may.words()
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn may(words: &str) -> May {
        May::from_words(words.split(','))
    }

    #[test]
    fn what_an_app_may_do_is_a_list_of_words() {
        let words = json!(["fs_read", "github.get_me", "folder:trips/2027", "site:api.a.example"]);
        let may: May = serde_json::from_value(words.clone()).unwrap();
        assert_eq!(may.capabilities, [Capability::FsRead]);
        assert_eq!((may.services.len(), may.folders.len(), may.sites.len()), (1, 1, 1));
        assert_eq!(json!(may), words);
        for wrong in ["root", "folder:../x", "folder:/etc", "folder:", "folder:C:"] {
            assert!(serde_json::from_value::<May>(json!([wrong])).is_err(), "{wrong}");
            assert!(May::from_words([wrong]).is_nothing(), "{wrong}");
        }
    }

    #[test]
    fn a_limit_is_never_a_gift() {
        for (app, most, both) in [
            ("fs_read, shell, a.b", "fs_read, web, a.b, c.d", "fs_read, a.b"),
            ("site:a.example, site:b.example", "site:b.example", "site:b.example"),
            ("fs_read", "nothing", ""),
            // Without a folder it is all of them.
            ("folder:notes", "", "folder:notes"),
            ("", "folder:notes", "folder:notes"),
            ("folder:notes/a, folder:b", "folder:notes", "folder:notes/a"),
            ("folder:notebook", "folder:notes", "folder:notes"),
        ] {
            assert_eq!(may(app).limited_to(&may(most)), may(both), "{app} in {most}");
            assert!(may(app).limited_to(&may(most)).is_in(&may(most)));
        }
        assert!(!may("").is_in(&may("folder:notes")) && may("folder:notes").is_in(&may("")));
        assert!(!may("site:a.example").is_in(&may("site:b.example")));
    }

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
