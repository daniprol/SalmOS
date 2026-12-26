//! The folder with the saved apps: one Lua file for each, such as `water-tracker.lua`. A first line
//! such as `-- tags: health, home` belongs to the drawer. The rest is the app.

use std::fs;
use std::io::ErrorKind;
use std::path::PathBuf;

use os_core::{App, AppInfo, Capability, IconName, OsError, SavedApp};

use crate::lua::pin::{is_pinned, pin, unpin};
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
            let is_app = path.extension().is_some_and(|ending| ending == "lua") && is_safe(&id);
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

    /// Whether an app can have this id. A file that the drawer couldn't read counts too, so that
    /// nothing is ever written over it.
    pub fn is_free(&self, id: &str) -> bool {
        self.text(id).is_none() && !self.path(id).exists()
    }

    fn path(&self, id: &str) -> PathBuf {
        self.folder.join(format!("{id}.lua"))
    }

    /// The app without the tags.
    pub fn code(&self, id: &str) -> Option<&str> {
        self.text(id).map(|text| split(text).1)
    }

    /// The app that has exactly this code, with the same limit at the top.
    pub fn with_code(&self, code: &str) -> Option<&str> {
        // Files from before there were services don't have this line.
        let older = code.strip_suffix(NO_SERVICES).unwrap_or(code);
        let mut apps = self.apps.iter();
        apps.find(|(_, text)| [code, older].contains(&split(text).1))
            .map(|(app, _)| app.info.id.as_str())
    }

    /// The app that has this code with any limit or none, for somebody who gets it from elsewhere.
    pub fn with_shared_code(&self, code: &str) -> Option<&str> {
        let mut apps = self.apps.iter();
        apps.find(|(_, text)| unpin(split(text).1) == unpin(code))
            .map(|(app, _)| app.info.id.as_str())
    }

    /// Writes the file of an app, or removes it without a `text`.
    pub fn put(&mut self, id: &str, text: Option<&str>) -> Result<(), OsError> {
        let path = self.path(id);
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
                match fs::remove_file(&path) {
                    // Somebody else removed it already.
                    Err(error) if error.kind() == ErrorKind::NotFound => {}
                    result => result.map_err(failed)?,
                }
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
        let services = app.as_ref().map(|app| app.services()).unwrap_or_default();
        let capabilities = app.map(|app| app.capabilities()).unwrap_or_default();
        self.apps.retain(|(known, _)| known.info.id != id);
        self.apps
            .push((SavedApp { info, tags, capabilities, services, foreign: Vec::new() }, text));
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

/// The tags and the code of a text that came from somewhere else. The code never starts with tags
/// again, because the drawer would take them for its own.
pub fn read(text: &str) -> (String, &str) {
    let (tags, mut code) = split(text);
    while code.starts_with(TAGS) {
        code = split(code).1;
    }
    (tags.join(", "), code)
}

/// The last line of an app with patches that uses no services.
const NO_SERVICES: &str = "app.services = {}\n";

/// What an app may do, which no patch can change.
#[derive(Debug, PartialEq)]
pub struct May {
    pub capabilities: Vec<Capability>,
    /// The tools of outside services.
    pub services: Vec<String>,
}

impl May {
    /// The code with a line that limits it to this, see [`crate::lua::pin`].
    pub fn pin(&self, code: &str) -> String {
        pin(code, &self.capabilities, &self.services)
    }

    pub fn of(app: &dyn App) -> Self {
        May { capabilities: app.capabilities(), services: app.services() }
    }

    /// Whether all of it is in `other` too.
    pub fn is_in(&self, other: &May) -> bool {
        self.capabilities.iter().all(|it| other.capabilities.contains(it))
            && self.services.iter().all(|it| other.services.contains(it))
    }
}

/// An app with its patches as one file. Each part has a scope of its own, as when they run one after
/// the other, so a `local` of the app stays hidden from its patches. The last lines
/// keep the capabilities and services as they were: a patch can't add to them, and must not after
/// saving either. The limit of a shared app stays at the top.
pub fn one_file(source: &str, patches: &[String], may: &May) -> String {
    if patches.is_empty() {
        return source.into();
    }
    let part = |title: &str, code: &str| format!("do {title}\n{}\nend\n", code.trim_end());
    let changes = (1..).zip(patches);
    let changes = changes.map(|(number, patch)| part(&format!("-- change {number}"), patch));
    let list = |names: String| names.trim_matches(['[', ']']).to_string();
    let capabilities = list(serde_json::to_string(&may.capabilities).unwrap_or_default());
    let services = list(serde_json::to_string(&may.services).unwrap_or_default());
    let services = match services.as_str() {
        "" => NO_SERVICES.to_string(),
        services => format!("app.services = {{ {services} }}\n"),
    };
    let last = format!("app.capabilities = {{ {capabilities} }}\n{services}");
    let code: String = [part("-- the first version", unpin(source))]
        .into_iter()
        .chain(changes)
        .chain([last])
        .collect();
    if is_pinned(source) { may.pin(&code) } else { code }
}

/// A name that is safe for a file: `My Timer!` becomes `my-timer`.
pub fn slug(name: &str, max: usize) -> String {
    let letters = name.to_lowercase();
    let words = letters.split(|letter: char| !letter.is_ascii_alphanumeric() && letter != '_');
    let words: Vec<&str> = words.filter(|word| !word.is_empty()).collect();
    let name: String = words.join("-").chars().take(max).collect();
    if name.is_empty() { "app".into() } else { name.trim_end_matches('-').into() }
}

/// Whether the name of a file can be the id of an app.
pub fn is_safe(id: &str) -> bool {
    !id.is_empty() && id.chars().all(|it| it.is_ascii_alphanumeric() || "-_".contains(it))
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
        assert_eq!(read("-- tags: a\n-- tags: b\nx"), ("a".into(), "x"), "no tags in the code");
        assert_eq!(read(&with_tags("a\nos.exit()", "x")), ("a, os.exit()".into(), "x"));
    }

    #[test]
    fn a_saved_app_from_before_there_were_services_is_still_known() {
        let folder = tempfile::tempdir().unwrap();
        let mut shelf =
            Shelf::open(folder.path().into(), |_, _| Err(OsError::Invalid("no app".into())));
        let may = May { capabilities: Vec::new(), services: Vec::new() };
        let now = one_file("app = {}", &["x = 1".into()], &may);
        assert!(now.ends_with(NO_SERVICES));
        shelf.put("old", Some(now.strip_suffix(NO_SERVICES).unwrap())).unwrap();
        assert_eq!(shelf.with_code(&now), Some("old"));
    }

    #[test]
    fn names_of_files_are_safe() {
        for (name, expected) in
            [("My Timer!", "my-timer"), ("../../etc/x", "etc-x"), ("", "app"), ("été", "t")]
        {
            assert_eq!(slug(name, 40), expected);
        }
        assert_eq!(slug(&format!("{} b", "a".repeat(39)), 40), "a".repeat(39));
        assert!(is_safe("my_timer-2") && !is_safe("") && !is_safe("a.b") && !is_safe("a/b"));
    }
}
