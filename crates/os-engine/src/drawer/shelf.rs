//! The folder with the saved apps: one Lua file for each, such as `water-tracker.lua`. A first line
//! such as `-- tags: health, home` belongs to the drawer. The rest is the app.

use std::fs;
use std::path::PathBuf;

use os_core::{AppInfo, IconName, OsError, SavedApp};

use crate::runtime::AppFromSource;

const TAGS: &str = "-- tags:";
const MAX_TAGS: usize = 8;
const MAX_TAG: usize = 24;

pub struct Shelf {
    folder: PathBuf,
    from_source: AppFromSource,
    /// Sorted by id.
    apps: Vec<(SavedApp, String)>,
}

impl Shelf {
    /// Without the folder, the drawer is empty. An app that can't start is there all the same,
    /// because the person may want to repair or remove it.
    pub fn open(folder: PathBuf, from_source: AppFromSource) -> Self {
        let mut shelf = Shelf { folder, from_source, apps: Vec::new() };
        let files = fs::read_dir(&shelf.folder).into_iter().flatten().flatten();
        for path in files.map(|entry| entry.path()) {
            let id = path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
            let is_app = path.extension().is_some_and(|ending| ending == "lua") && id == slug(&id);
            if let (true, Ok(text)) = (is_app, fs::read_to_string(&path)) {
                shelf.keep(&id, text);
            }
        }
        shelf
    }

    pub fn apps(&self) -> impl Iterator<Item = &SavedApp> {
        self.apps.iter().map(|(app, _)| app)
    }

    /// The whole file of an app.
    pub fn text(&self, id: &str) -> Option<&str> {
        self.apps.iter().find(|(app, _)| app.info.id == id).map(|(_, text)| text.as_str())
    }

    /// The app without the tags.
    pub fn code(&self, id: &str) -> Option<&str> {
        self.text(id).map(|text| split(text).1)
    }

    /// The app that has exactly this code.
    pub fn with_code(&self, code: &str) -> Option<&str> {
        let mut apps = self.apps.iter();
        apps.find(|(_, text)| split(text).1 == code).map(|(app, _)| app.info.id.as_str())
    }

    /// Writes the file of an app, or removes it without a `text`.
    pub fn put(&mut self, id: &str, text: Option<&str>) -> Result<(), OsError> {
        let path = self.folder.join(format!("{id}.lua"));
        let failed = |error| OsError::File(format!("{}: {error}", path.display()));
        match text {
            Some(text) => {
                fs::create_dir_all(&self.folder).map_err(failed)?;
                // A crash in the middle must not leave half an app.
                let new = path.with_extension("new");
                fs::write(&new, text).and_then(|()| fs::rename(&new, &path)).map_err(failed)?;
                self.keep(id, text.into());
            }
            None => {
                fs::remove_file(&path).map_err(failed)?;
                self.apps.retain(|(app, _)| app.info.id != id);
            }
        }
        Ok(())
    }

    fn keep(&mut self, id: &str, text: String) {
        let (tags, code) = split(&text);
        let app = (self.from_source)(id, code).ok();
        let info = AppInfo {
            id: id.into(),
            title: app.as_ref().map_or(id, |app| app.title()).into(),
            icon: app.as_ref().map_or(IconName::Warning, |app| app.icon()),
        };
        let capabilities = app.map(|app| app.capabilities()).unwrap_or_default();
        self.apps.retain(|(known, _)| known.info.id != id);
        self.apps.push((SavedApp { info, tags, capabilities }, text));
        self.apps.sort_by(|(a, _), (b, _)| a.info.id.cmp(&b.info.id));
    }
}

/// The file of an app with these tags, separated by commas.
pub fn with_tags(tags: &str, code: &str) -> String {
    let tags = read_tags(tags);
    if tags.is_empty() { code.into() } else { format!("{TAGS} {}\n{code}", tags.join(", ")) }
}

/// The tags and the code.
fn split(text: &str) -> (Vec<String>, &str) {
    match text.strip_prefix(TAGS).map(|rest| rest.split_once('\n').unwrap_or((rest, ""))) {
        Some((tags, code)) => (read_tags(tags), code),
        None => (Vec::new(), text),
    }
}

fn read_tags(text: &str) -> Vec<String> {
    let mut tags: Vec<String> = Vec::new();
    for tag in text.split([',', '\n']) {
        let tag: String = tag.trim().chars().take(MAX_TAG).collect();
        if !tag.is_empty() && !tags.contains(&tag) && tags.len() < MAX_TAGS {
            tags.push(tag);
        }
    }
    tags
}

/// The tags and the code of a file that came from somewhere else.
pub fn read(text: &str) -> (String, &str) {
    let (tags, code) = split(text);
    (tags.join(", "), code)
}

/// An app with its patches as one file. Each part has a scope of its own, as when they run one after
/// the other, so a `local` of the app stays hidden from its patches.
pub fn one_file(source: &str, patches: &[String]) -> String {
    if patches.is_empty() {
        return source.into();
    }
    let part = |title: &str, code: &str| format!("do {title}\n{}\nend\n", code.trim_end());
    let changes = (1..).zip(patches);
    let changes = changes.map(|(number, patch)| part(&format!("-- change {number}"), patch));
    [part("-- the first version", source)].into_iter().chain(changes).collect()
}

/// A name that is safe for a file: `My Timer!` becomes `my-timer`.
pub fn slug(name: &str) -> String {
    let letters = name.to_lowercase();
    let words = letters.split(|letter: char| !letter.is_ascii_alphanumeric() && letter != '_');
    let words: Vec<&str> = words.filter(|word| !word.is_empty()).collect();
    if words.is_empty() { "app".into() } else { words.join("-").chars().take(40).collect() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tags_are_the_first_line_and_not_a_part_of_the_code() {
        let text = with_tags(" home ,health,, home", "app = {}\n");
        assert_eq!(text, "-- tags: home, health\napp = {}\n");
        assert_eq!(read(&text), ("home, health".into(), "app = {}\n"));
        assert_eq!(with_tags("", "x"), "x");
        assert_eq!(read(&with_tags("a\nos.exit()", "x")), ("a, os.exit()".into(), "x"));
    }

    #[test]
    fn names_of_files_are_safe() {
        for (name, expected) in
            [("My Timer!", "my-timer"), ("../../etc/x", "etc-x"), ("", "app"), ("été", "t")]
        {
            assert_eq!(slug(name), expected);
        }
    }
}
