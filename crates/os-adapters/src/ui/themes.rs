//! The collection of themes: the built-in ones, and those that people add as JSON files.

use std::path::Path;
use std::sync::{Arc, PoisonError, RwLock};

use os_look::Theme;
use os_look::theme::{all, from_json, hard_to_read};

/// Every copy is the same collection, so what is added in one place is there for all.
#[derive(Clone)]
pub struct Themes(Arc<RwLock<Known>>);

struct Known {
    all: Vec<Arc<Theme>>,
    /// One that the person looks at before they add it. Only a preview can show it.
    seen: Option<Arc<Theme>>,
}

impl Default for Themes {
    fn default() -> Self {
        Themes::built_in()
    }
}

impl Themes {
    pub fn built_in() -> Self {
        let all = all().into_iter().map(Arc::new).collect();
        Themes(Arc::new(RwLock::new(Known { all, seen: None })))
    }

    /// Adds every `*.json` file of a folder, one theme per file. A theme with the id of an
    /// earlier one replaces it. Returns one line per problem: a broken file never stops the OS.
    pub fn add_folder(&self, folder: &Path) -> Vec<String> {
        let Ok(entries) = std::fs::read_dir(folder) else { return Vec::new() };
        let mut paths: Vec<_> = entries.flatten().map(|entry| entry.path()).collect();
        paths.retain(|path| path.extension().is_some_and(|extension| extension == "json"));
        paths.sort();

        let mut problems = Vec::new();
        for path in paths {
            match read(&path, &self.all()) {
                Ok(theme) => {
                    for problem in hard_to_read(&theme) {
                        problems.push(format!("{}: hard to read: {problem}", path.display()));
                    }
                    self.add(theme);
                }
                Err(error) => problems.push(format!("{}: {error}", path.display())),
            }
        }
        problems
    }

    pub(super) fn add(&self, theme: Theme) {
        self.change(|known| match known.all.iter_mut().find(|it| it.id == theme.id) {
            Some(old) => *old = Arc::new(theme),
            None => known.all.push(Arc::new(theme)),
        });
    }

    pub(super) fn remove(&self, id: &str) {
        self.change(|known| known.all.retain(|theme| theme.id != id));
    }

    pub(super) fn see(&self, theme: Theme) {
        self.change(|known| known.seen = Some(Arc::new(theme)));
    }

    fn change(&self, change: impl FnOnce(&mut Known)) {
        change(&mut self.0.write().unwrap_or_else(PoisonError::into_inner));
    }

    pub fn all(&self) -> Vec<Arc<Theme>> {
        self.0.read().unwrap_or_else(PoisonError::into_inner).all.clone()
    }

    /// The theme with this id, or the first one when there is no such theme.
    pub fn find(&self, id: &str) -> Arc<Theme> {
        let all = self.all();
        all.iter().find(|theme| theme.id == id).unwrap_or(&all[0]).clone()
    }

    /// Also the one that the person is looking at.
    pub fn get(&self, id: &str) -> Option<Arc<Theme>> {
        let known = self.0.read().unwrap_or_else(PoisonError::into_inner);
        known.all.iter().chain(&known.seen).find(|theme| theme.id == id).cloned()
    }
}

fn read(path: &Path, known: &[Arc<Theme>]) -> Result<Theme, String> {
    let json = std::fs::read_to_string(path).map_err(|error| error.to_string())?;
    from_json(&json, known)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unknown_themes_fall_back_to_the_first() {
        let themes = Themes::built_in();
        assert_eq!(themes.find("winxp").name, "Windows XP");
        assert_eq!(themes.find("no such theme"), themes.all()[0]);
        assert_eq!(themes.get("no such theme"), None);
    }

    #[test]
    fn a_folder_adds_and_replaces_themes_and_reports_broken_files() {
        let folder = tempfile::tempdir().unwrap();
        let write = |name: &str, json: &str| std::fs::write(folder.path().join(name), json);
        write("a.json", r#"{ "id": "win95", "name": "My 95", "like": "win95" }"#).unwrap();
        write(
            "b.json",
            r##"{ "id": "faint", "name": "Faint", "like": "win95", "text": "#c0c0c0" }"##,
        )
        .unwrap();
        write("c.json", "{").unwrap();

        let themes = Themes::built_in();
        let before = themes.all().len();
        let problems = themes.add_folder(folder.path());
        assert_eq!(themes.all().len(), before + 1);
        assert_eq!(themes.find("win95").name, "My 95");
        assert_eq!(problems.len(), 3, "{problems:?}");
        assert!(problems[0].contains("text has contrast 1.0"));
        assert!(problems[2].contains("c.json"));
    }
}
