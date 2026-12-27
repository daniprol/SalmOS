//! What an app may do, as a list of words.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::is_inside;
use crate::app::{App, Capability};

const FOLDER: &str = "folder:";
const SITE: &str = "site:";
/// In the place of a website: those that the person adds.
const ADDED: &str = "*";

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
    /// The websites that it can get data from, such as `api.weather.example`. Without any, it is none. A `*` is
    /// no website and allows nothing. With it, the person can add websites, and each of them is here too.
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

    /// Whether the person can add websites.
    pub fn takes_sites(&self) -> bool {
        self.sites.iter().any(|it| it == ADDED)
    }

    /// The websites that the person added to what the app asks for.
    pub fn sites_beyond(&self, asks: &May) -> Vec<String> {
        self.sites.iter().filter(|it| !asks.sites.contains(it)).cloned().collect()
    }

    /// What is in both of them. An app with a `*` has the websites of `most` too: they are there because the
    /// person added them, or saw them before they got the app.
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
        let mut sites = both(&self.sites, &most.sites);
        if self.takes_sites() {
            sites.extend(most.sites_beyond(self));
        }
        let capabilities = self.capabilities.iter().copied();
        May {
            capabilities: capabilities.filter(|it| most.capabilities.contains(it)).collect(),
            services: both(&self.services, &most.services),
            folders,
            sites,
        }
    }

    /// The same with these folders and websites, or why one of them can't be right.
    pub fn with_places(mut self, folders: &[String], sites: &[String]) -> Result<May, String> {
        folders.iter().try_for_each(|folder| self.add(&format!("{FOLDER}{folder}")))?;
        sites.iter().try_for_each(|site| self.add(&format!("{SITE}{site}")))?;
        Ok(self)
    }

    /// Whether it has this word.
    pub fn has(&self, word: &str) -> bool {
        self.words().iter().any(|it| it == word)
    }

    /// Whether it says where the app keeps to, and not only what it can do.
    pub fn has_places(&self) -> bool {
        !self.folders.is_empty() || !self.sites.is_empty()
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
            let site = site.to_lowercase();
            if site != ADDED && !is_site(&site) {
                return Err(format!(
                    "`{site}` is no website. Write only its name, such as `a.example`"
                ));
            }
            self.sites.push(site);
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

/// Only a name, so that the person sees all of it: no path, no port, and no
/// part that stands for many names.
fn is_site(name: &str) -> bool {
    let is_part = |part: &str| {
        !part.is_empty() && part.chars().all(|it| it.is_ascii_alphanumeric() || it == '-')
    };
    name.split('.').all(is_part)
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
        for wrong in [
            "root",
            "folder:../x",
            "folder:/etc",
            "folder:",
            "folder:C:",
            "site:",
            "site:a.b/c",
            "site:*.example",
        ] {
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
            // What the person adds goes into the limit. What only the code names doesn't count.
            ("site:*", "site:*, site:a.example", "site:*, site:a.example"),
            ("site:*", "site:a.example", "site:a.example"),
            ("site:*, site:b.example", "site:*", "site:*"),
            ("site:b.example", "site:*", ""),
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
}
