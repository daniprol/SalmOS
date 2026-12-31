//! The folder with the saved apps: one Lua file for each, such as `water-tracker.lua`. Its first lines can
//! belong to the drawer, see [`Head`]. The rest is the app.

use std::fs;
use std::io::ErrorKind;
use std::path::PathBuf;

use os_core::{AppInfo, IconName, Installed, May, OsError, PackageSource, SavedApp};

use crate::lua::pin::{is_pinned, pin, unpin};
use crate::reviews::code_id;
use crate::runtime::AppFromSource;
use crate::wasm::Programs;
use crate::wasm::programs::MakeApp;

const TAGS: &str = "-- tags:";
const PACKAGE: &str = "-- package:";
const READS: &str = "-- reads:";
const MAX_TAGS: usize = 8;
const MAX_TAG: usize = 24;

/// The first lines of a file in the drawer. They are part of the file, so Undo brings them back too:
///
/// ```lua
/// -- tags: health, home
/// -- package: { "id": "water", "version": "1.2", ... }
/// -- reads: github.list_issues, github.issue_read
/// ```
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Head {
    pub tags: Vec<String>,
    /// Set when the app came as a package.
    pub installed: Option<Installed>,
    /// The tools that only read at a service, which the person let it use for always.
    pub agreed: Vec<String>,
}

pub struct Shelf {
    folder: PathBuf,
    from_source: MakeApp,
    /// Sorted by id.
    apps: Vec<(SavedApp, String)>,
}

impl Shelf {
    /// Without the folder, the drawer is empty. An app that can't start is there all the same,
    /// because the person may want to repair or remove it.
    pub fn open(folder: PathBuf, from_source: AppFromSource) -> Self {
        let from_source = Programs::open(&folder).or(from_source);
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

    /// The programs of the compiled apps in here.
    pub fn programs(&self) -> Programs {
        Programs::open(&self.folder)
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

    /// The app without the lines of the drawer.
    pub fn code(&self, id: &str) -> Option<&str> {
        self.text(id).map(|text| read(text).1)
    }

    /// The app that has exactly this code, with the same limit at the top.
    pub fn with_code(&self, code: &str) -> Option<&str> {
        // Files from before there were services don't have this line.
        let older = code.strip_suffix(NO_SERVICES).unwrap_or(code);
        let mut apps = self.apps.iter();
        apps.find(|(_, text)| [code, older].contains(&read(text).1))
            .map(|(app, _)| app.info.id.as_str())
    }

    /// The app that has this code with any limit or none, for somebody who gets it from elsewhere.
    pub fn with_shared_code(&self, code: &str) -> Option<&str> {
        let mut apps = self.apps.iter();
        apps.find(|(_, text)| unpin(read(text).1) == unpin(code))
            .map(|(app, _)| app.info.id.as_str())
    }

    /// Where an app is from. `None` for the person's own.
    pub fn source(&self, id: &str) -> Option<&PackageSource> {
        let app = self.apps().find(|app| app.info.id == id)?;
        app.installed.as_ref().map(|installed| &installed.source)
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

    /// What the app would do without the limit of the person.
    fn asks(&self, id: &str, code: &str, may: &May, installed: Option<&Installed>) -> May {
        let free = is_pinned(code).then(|| (self.from_source)(id, unpin(code)).ok()).flatten();
        let asks = free.map_or_else(|| may.clone(), |app| May::of(app.as_ref()));
        installed.map_or_else(|| asks.clone(), |it| asks.limited_to(&it.asks))
    }

    fn keep(&mut self, id: &str, text: String) {
        let (Head { tags, installed, agreed }, code) = read(&text);
        let app = (self.from_source)(id, code).ok();
        let info = AppInfo {
            id: id.into(),
            title: app.as_ref().map_or(id, |app| app.title()).into(),
            icon: app.as_ref().map_or(IconName::Warning, |app| app.icon()),
            has_card: app.as_ref().is_some_and(|app| app.card().is_some()),
            parts: app.as_ref().map(|app| app.parts()).unwrap_or_default(),
            tells: app.as_ref().map(|app| app.tells()).unwrap_or_default(),
        };
        let may = app.map(|app| May::of(app.as_ref())).unwrap_or_default();
        let asks = self.asks(id, code, &may, installed.as_ref());
        let code = code_id(code, &asks);
        self.apps.retain(|(known, _)| known.info.id != id);
        self.apps.push((
            SavedApp {
                info,
                tags,
                may,
                asks,
                agreed,
                installed,
                code,
                update: String::new(),
                holds: String::new(),
                foreign: Vec::new(),
            },
            text,
        ));
        self.apps.sort_by(|(a, _), (b, _)| a.info.id.cmp(&b.info.id));
    }
}

impl Head {
    /// The file of an app with these lines at the top. Lines like them in the code itself are left out, because
    /// whoever wrote it could say yes in the place of the person.
    pub fn above(&self, code: &str) -> String {
        let mut text = String::new();
        if !self.tags.is_empty() {
            text += &format!("{TAGS} {}\n", self.tags.join(", "));
        }
        // Text in JSON never has a line break of its own.
        if let Some(package) = self.installed.as_ref().and_then(|it| serde_json::to_string(it).ok())
        {
            text += &format!("{PACKAGE} {package}\n");
        }
        if !self.agreed.is_empty() {
            text += &format!("{READS} {}\n", self.agreed.join(", "));
        }
        text + read(code).1
    }
}

/// The lines at the top, and the code. The code never starts with such a line, because the drawer would
/// take it for its own the next time.
pub fn read(text: &str) -> (Head, &str) {
    let mut head = Head::default();
    let mut code = text;
    loop {
        let (line, rest) = code.split_once('\n').unwrap_or((code, ""));
        if let Some(tags) = line.strip_prefix(TAGS) {
            // Only the first ones count.
            if head.tags.is_empty() {
                head.tags = read_tags(tags);
            }
        } else if let Some(package) = line.strip_prefix(PACKAGE) {
            head.installed = head.installed.or_else(|| serde_json::from_str(package).ok());
        } else if let Some(tools) = line.strip_prefix(READS) {
            if head.agreed.is_empty() {
                let tools = tools.split(',').map(|tool| tool.trim().to_string());
                head.agreed = tools.filter(|tool| !tool.is_empty()).collect();
            }
        } else {
            return (head, code);
        }
        code = rest;
    }
}

/// The words between commas. More than a few, or long ones, are left out.
pub fn read_tags(text: &str) -> Vec<String> {
    let mut tags: Vec<String> = Vec::new();
    for tag in text.split([',', '\n']) {
        let tag: String = tag.trim().chars().take(MAX_TAG).collect();
        if !tag.is_empty() && !tags.contains(&tag) && tags.len() < MAX_TAGS {
            tags.push(tag);
        }
    }
    tags
}

/// The last line of an app with patches that uses no services.
const NO_SERVICES: &str = "app.services = {}\n";

/// An app with its patches as one file. Each part has a scope of its own, as when they run one after
/// the other, so a `local` of the app stays hidden from its patches. The last lines
/// keep the capabilities and services as they were: a patch can't add to them, and must not after
/// saving either. The limit of a shared app stays at the top.
pub fn one_file(source: &str, patches: &[String], may: &May) -> String {
    // The person sees where the app keeps to, so from here on its code can't change that.
    let is_limit = is_pinned(source) || may.has_places();
    if patches.is_empty() {
        return if is_limit { pin(source, may) } else { source.into() };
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
    if is_limit { pin(&code, may) } else { code }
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
    use os_core::PackageSource;

    use super::*;

    #[test]
    fn the_first_lines_are_not_a_part_of_the_code() {
        let installed = Installed {
            id: "water".into(),
            version: "1.2".into(),
            about: "two\nlines".into(),
            source: PackageSource::File { path: "water.salmos".into() },
            needs: "0.7".into(),
            asks: May::from_words(["fs_read"]),
            is_changed: false,
            skipped: String::new(),
        };
        let tags = read_tags(" home ,health,, home");
        let agreed = vec!["github.get_me".to_string(), "github.list_issues".into()];
        let head = Head { tags, installed: Some(installed), agreed };
        let text = head.above("app = {}\n");
        assert_eq!(text.lines().count(), 4);
        assert!(text.starts_with("-- tags: home, health\n-- package: {"), "{text}");
        assert_eq!(read(&text), (head, "app = {}\n"));
        assert_eq!(Head::default().above("x"), "x");
        assert_eq!(
            Head::default().above("-- reads: github.get_me\nx"),
            "x",
            "nobody else says yes"
        );
        let (head, code) = read("-- tags: a\n-- package: {}\n-- tags: b\nx");
        assert_eq!((head.tags, head.installed, code), (vec!["a".into()], None, "x"));
        assert_eq!(read_tags("a\nos.exit()"), ["a", "os.exit()"]);
    }

    #[test]
    fn a_saved_app_from_before_there_were_services_is_still_known() {
        let folder = tempfile::tempdir().unwrap();
        let mut shelf =
            Shelf::open(folder.path().into(), |_, _| Err(OsError::Invalid("no app".into())));
        let may = May::default();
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
