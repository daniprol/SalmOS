//! What has content that is not from the person, and where that is from. Only data: who reads and
//! writes what is in [`super`].

use std::collections::BTreeMap;
use std::path::{Component, Path};

use os_core::Source;
use serde::{Deserialize, Serialize};

/// Of something with more sources than this, nobody needs all the names. Then it is a source itself.
const MAX_SOURCES: usize = 4;
/// Folders with what an installation gets, or what is built from it.
pub const PACKAGES: [&str; 4] = [".venv", "node_modules", "target", "vendor"];

#[derive(Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct Marks {
    /// By the path of a file or folder. A mark never goes away, because Undo can bring back what was
    /// in a file.
    files: BTreeMap<String, Vec<Source>>,
    /// By the id of the window. No other window ever gets the same one.
    windows: BTreeMap<String, Vec<Source>>,
    /// By the id of an app in the drawer: what is in its code, or in what it remembers. A mark never
    /// goes away, because what an app remembers stays when it gets another code or is removed.
    apps: BTreeMap<String, Vec<Source>>,
    /// An agent has read something foreign, so the apps that show what the agents did have it too.
    #[serde(default)]
    pub reports: bool,
}

impl Marks {
    /// Where a file, or the folder that it is in, got something from.
    pub fn of_file(&self, path: &str) -> Vec<Source> {
        let path = plain(path);
        united(self.files.iter().filter(|(mark, _)| Path::new(&path).starts_with(mark)))
    }

    /// The same for everything in a folder. Installed packages don't count, because nobody means them
    /// when they look at the folder around them.
    pub fn around(&self, path: &str) -> Vec<Source> {
        let folder = plain(path);
        let is_package = |mark: &str| mark.split('/').any(|name| PACKAGES.contains(&name));
        let is_in = |mark: &str| Path::new(mark).starts_with(&folder) && !is_package(mark);
        let mut sources = self.of_file(path);
        add_all(&mut sources, united(self.files.iter().filter(|(mark, _)| is_in(mark))));
        sources
    }

    pub fn of_window(&self, id: &str) -> Vec<Source> {
        self.windows.get(id).cloned().unwrap_or_default()
    }

    pub fn of_app(&self, id: &str) -> Vec<Source> {
        self.apps.get(id).cloned().unwrap_or_default()
    }

    /// Returns whether that is new.
    pub fn add_file(&mut self, path: &str, sources: &[Source]) -> bool {
        let known = self.of_file(path);
        if sources.iter().all(|source| known.contains(source)) {
            return false;
        }
        let whole = Source::File { path: path.into() };
        add(self.files.entry(plain(path)).or_default(), sources, whole)
    }

    pub fn add_window(&mut self, id: &str, title: &str, sources: &[Source]) -> bool {
        let whole = Source::Window { id: id.into(), title: title.into() };
        add(self.windows.entry(id.into()).or_default(), sources, whole)
    }

    /// The person keeps the app of a window.
    pub fn keep_app(&mut self, window_id: &str, app_id: &str) -> bool {
        self.add_app(app_id, &self.of_window(window_id))
    }

    pub fn add_app(&mut self, app_id: &str, sources: &[Source]) -> bool {
        if sources.is_empty() {
            return false;
        }
        let whole = Source::Window { id: app_id.into(), title: app_id.into() };
        add(self.apps.entry(app_id.into()).or_default(), sources, whole)
    }
}

fn add(known: &mut Vec<Source>, sources: &[Source], whole: Source) -> bool {
    if known.iter().any(|it| it.covers(&whole)) {
        return false;
    }
    let is_new = add_all(known, sources.to_vec());
    if known.len() > MAX_SOURCES {
        *known = vec![whole];
    }
    is_new
}

/// Adds the sources that are not there yet. Returns whether there were some.
pub(crate) fn add_all(known: &mut Vec<Source>, sources: Vec<Source>) -> bool {
    let mut is_new = false;
    for source in sources.into_iter() {
        if known.iter().any(|it| it.covers(&source)) {
            continue;
        }
        is_new = true;
        if !known.iter_mut().any(|it| it.join(&source)) {
            known.push(source);
        }
    }
    is_new
}

fn united<'a>(marks: impl Iterator<Item = (&'a String, &'a Vec<Source>)>) -> Vec<Source> {
    let mut all = Vec::new();
    marks.for_each(|(_, sources)| {
        add_all(&mut all, sources.clone());
    });
    all
}

/// Without the parts that say nothing: `a/b` for `./A//b`. The workspace itself is empty. Some disks
/// don't know upper and lower case apart, and there it would be the same file.
fn plain(path: &str) -> String {
    let names = Path::new(path).components().filter_map(|part| match part {
        Component::Normal(name) => Some(name.to_string_lossy().to_lowercase()),
        _ => None,
    });
    names.collect::<Vec<_>>().join("/")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(site: &str) -> Source {
        Source::Page { site: site.into() }
    }

    #[test]
    fn a_folder_has_what_is_in_it_and_gives_what_it_has() {
        let mut marks = Marks::default();
        assert!(marks.add_file("Site", &[page("a.example")]));
        assert!(marks.add_file("site/b.md", &[page("b.example")]));
        assert!(!marks.add_file("site/c.md", &[page("a.example")]), "its folder has it");
        assert_eq!(marks.of_file("site/b.md"), [page("a.example"), page("b.example")]);
        assert_eq!(marks.of_file("./site/new.md"), [page("a.example")]);
        assert_eq!(marks.of_file("site2"), []);
        assert_eq!(marks.around("."), [page("a.example"), page("b.example")]);
        marks.add_file("web/node_modules/x", &[page("c.example")]);
        assert_eq!(marks.around("web"), []);
    }

    #[test]
    fn a_window_with_many_sources_is_one_itself() {
        let mut marks = Marks::default();
        for number in 0..9 {
            marks.add_window("terminal", "Terminal", &[page(&number.to_string())]);
        }
        let whole = Source::Window { id: "terminal".into(), title: "Terminal".into() };
        assert_eq!(marks.of_window("terminal"), [whole]);
    }
}
