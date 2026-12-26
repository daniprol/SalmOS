//! The collection of themes: the built-in ones, and those that people add as JSON files.

use std::path::Path;
use std::sync::{Arc, PoisonError, RwLock};

use os_core::{Desktop, Sizes};
use os_look::Theme;
use os_look::theme::{self, all, from_json, hard_to_read};

/// Every copy is the same collection, so what is added in one place is there for all.
#[derive(Clone)]
pub struct Themes(Arc<RwLock<Known>>);

struct Known {
    all: Vec<Arc<Theme>>,
    /// One that the person looks at before they add it. Only a preview can show it.
    seen: Option<Arc<Theme>>,
    /// The last one that the desktop had in other sizes, and the one it was made from.
    sized: Option<(Arc<Theme>, Sizes, Arc<Theme>)>,
}

impl Default for Themes {
    fn default() -> Self {
        Themes::built_in()
    }
}

impl Themes {
    pub fn built_in() -> Self {
        let all = all().into_iter().map(Arc::new).collect();
        Themes(Arc::new(RwLock::new(Known { all, seen: None, sized: None })))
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

    /// The theme of a desktop in the sizes that its person chose.
    pub fn of(&self, desktop: &Desktop) -> Arc<Theme> {
        self.in_sizes(&desktop.theme, desktop.sizes)
    }

    pub fn in_sizes(&self, id: &str, sizes: Sizes) -> Arc<Theme> {
        let theme = self.find(id);
        if sizes.is_usual() {
            return theme;
        }
        let known = self.0.read().unwrap_or_else(PoisonError::into_inner).sized.clone();
        let is_same = |(from, by, _): &(Arc<Theme>, Sizes, Arc<Theme>)| {
            Arc::ptr_eq(from, &theme) && *by == sizes
        };
        if let Some((.., sized)) = known.filter(is_same) {
            return sized;
        }
        let sized = Arc::new(theme.sized(factors(sizes)));
        self.change(|known| known.sized = Some((theme, sizes, sized.clone())));
        sized
    }

    /// Also the one that the person is looking at.
    pub fn get(&self, id: &str) -> Option<Arc<Theme>> {
        let known = self.0.read().unwrap_or_else(PoisonError::into_inner);
        known.all.iter().chain(&known.seen).find(|theme| theme.id == id).cloned()
    }
}

fn factors(sizes: Sizes) -> theme::Sizes {
    theme::Sizes {
        text: Sizes::factor(sizes.text),
        code: Sizes::factor(sizes.code),
        icons: Sizes::factor(sizes.icons),
        desktop_icons: Sizes::factor(sizes.desktop_icons),
        controls: Sizes::factor(sizes.controls),
        spacing: Sizes::factor(sizes.spacing),
        taskbar: Sizes::factor(sizes.taskbar),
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
    fn a_theme_in_other_sizes_is_made_only_once() {
        let themes = Themes::built_in();
        let usual = Desktop { theme: "winxp".into(), ..Desktop::default() };
        assert!(Arc::ptr_eq(&themes.of(&usual), &themes.find("winxp")));
        let large = Desktop { sizes: Sizes { text: 150, ..Sizes::default() }, ..usual };
        let sized = themes.of(&large);
        assert_eq!(sized.body.size, themes.find("winxp").body.size * 1.5);
        assert!(Arc::ptr_eq(&sized, &themes.of(&large)));
        themes.add(Theme { name: "Mine".into(), ..(*themes.find("winxp")).clone() });
        assert_eq!(themes.of(&large).name, "Mine");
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
