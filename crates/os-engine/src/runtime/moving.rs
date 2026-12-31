//! Takes what a person has made of their SalmOS to another computer: the look, the apps of the drawer with
//! what they remember, and the files. It goes from device to device, or as a file in the workspace.
//!
//! A key never goes along, nor the agent and what it may do. What is on the new computer stays: an app or a
//! file that is there already is left out.

use std::collections::BTreeMap;
use std::fs;

use base64::{Engine, engine::general_purpose::STANDARD};
use os_core::{
    Actor, Baggage, Capability, Command, Message, OsError, Package, PackageKind, PackedFile,
    Settings, Source, tr, tr_with,
};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use super::Runtime;
use super::sizes::check_sizes;
use crate::drawer::{Head, is_safe, read};
use crate::effects::{Request, are_ordinary};
use crate::lua::pin::pin;
use crate::permissions::paths::is_private;
use crate::search::files::list;

/// The file in the workspace.
pub(crate) const SETTINGS_FILE: &str = "settings.salmos";
/// The settings that make sense on every computer. The scale belongs to a screen.
const SETTINGS: [&str; 5] = ["language", "sizes", "shortcuts", "icons", "bookmarks"];
/// More doesn't go from device to device in one piece.
const MAX_FILES_BYTES: u64 = 40 * 1024 * 1024;

const APPS: &str = "apps/";
const MEMORY: &str = "memory/";
const FILES: &str = "files/";

/// What is in [`Package::data`].
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Along {
    theme: Option<String>,
    settings: Map<String, Value>,
    /// The page of the person about themselves. Only from device to device.
    about_you: Option<String>,
    /// What is not from the person, by its path in the package. See [`crate::origin`].
    foreign: BTreeMap<String, Vec<Source>>,
    /// How many files were too large.
    left_out: usize,
}

impl Runtime {
    /// Packs what the person chose.
    pub fn pack(&mut self, what: Baggage) -> Package {
        let (mut files, mut along) = (BTreeMap::new(), Along::default());
        if what.look {
            let all = json!(self.settings);
            let kept = SETTINGS.map(|key| (key.to_string(), all[key].clone()));
            along.settings = kept.into_iter().collect();
            along.theme = Some(self.theme().into());
            along.about_you = Some(self.settings.about_you.clone());
        }
        if what.apps {
            let ids: Vec<String> = self.drawer.apps().map(|app| app.info.id.clone()).collect();
            for id in ids {
                let path = format!("{APPS}{id}.lua");
                let text = self.drawer.text(&id).unwrap_or_default().to_string();
                along.foreign.insert(path.clone(), self.marks.of_app(&id));
                files.insert(path, PackedFile::Text(text));
                // A damaged memory stays here.
                if let Ok(Some(memory)) = self.memory.read(&id) {
                    let text = PackedFile::Text(memory.to_string());
                    files.insert(format!("{MEMORY}{id}.json"), text);
                }
            }
        }
        if what.files {
            along.left_out = self.pack_files("", FILES, &mut files, &mut along.foreign);
        }
        along.foreign.retain(|_, sources| !sources.is_empty());
        Package {
            id: "settings".into(),
            name: tr_with("Settings of {name}", &[("name", &self.device_name())]),
            version: env!("CARGO_PKG_VERSION").into(),
            kind: PackageKind::Settings,
            data: Some(json!(along)),
            files,
            ..Package::default()
        }
    }

    /// The files that a search finds in a folder, so nothing hidden, and nothing that may be a key. Their paths
    /// get `prefix`. Returns how many were too large.
    pub(crate) fn pack_files(
        &self,
        folder: &str,
        prefix: &str,
        files: &mut BTreeMap<String, PackedFile>,
        foreign: &mut BTreeMap<String, Vec<Source>>,
    ) -> usize {
        let root = self.workspace.root().join(folder);
        let (mut left, mut left_out) = (MAX_FILES_BYTES, 0);
        for file in list(&root).into_iter().filter(|file| !file.is_dir) {
            let full = root.join(&file.path);
            let size = fs::metadata(&full).map_or(u64::MAX, |details| details.len());
            if is_private(&file.path) || file.path == SETTINGS_FILE {
                continue;
            }
            let bytes = Some(size).filter(|size| *size <= left && are_ordinary(&file.path));
            let Some(bytes) = bytes.and_then(|_| fs::read(&full).ok()) else {
                left_out += 1;
                continue;
            };
            left = left.saturating_sub(bytes.len() as u64);
            let packed = String::from_utf8(bytes).map(PackedFile::Text).unwrap_or_else(|error| {
                PackedFile::Bytes { base64: STANDARD.encode(error.as_bytes()) }
            });
            let path = format!("{prefix}{}", file.path);
            let whole =
                if folder.is_empty() { file.path } else { format!("{folder}/{}", file.path) };
            foreign.insert(path.clone(), self.marks.of_file(&whole));
            files.insert(path, packed);
        }
        left_out
    }

    /// Unpacks what came from another device, and says what it was.
    pub fn unpack(&mut self, package: &Package, from: &str) {
        let words = self.bring(package, None).unwrap_or_else(|error| error.to_string());
        let words = tr_with("From {name}: {what}", &[("name", &from), ("what", &words)]);
        self.devices.note = words;
        self.version += 1;
    }

    /// `source` is for a package that may be somebody else's. Then its apps are limited like shared ones.
    fn bring(&mut self, package: &Package, source: Option<Source>) -> Result<String, OsError> {
        if package.kind != PackageKind::Settings {
            return Err(OsError::Invalid(tr("this file has no settings in it").into()));
        }
        let along = package.data.clone().unwrap_or_default();
        let along: Along = serde_json::from_value(along).unwrap_or_default();
        let mut words = Vec::new();
        // In a file, somebody else could speak to the agent as the person.
        let about = along.about_you.as_ref().filter(|_| source.is_none());
        if let Some(about) = about.filter(|text| !Settings::is_too_much_about_you(text))
            && self.settings.about_you.is_empty()
        {
            self.settings.about_you.clone_from(about);
        }
        if !along.settings.is_empty() {
            self.bring_look(&along)?;
            words.push(tr("the look and the settings").to_string());
        }
        let (mut apps, mut new_files, mut stay) = (0, 0, along.left_out);
        for (path, file) in &package.files {
            let mut foreign = along.foreign.get(path).cloned().unwrap_or_default();
            foreign.extend(source.clone());
            if let (Some(id), PackedFile::Text(text)) = (app_of(path), file) {
                let memory = package.text(&format!("{MEMORY}{id}.json"));
                match self.bring_app(id, text, memory, &foreign, source.is_some()) {
                    Ok(true) => apps += 1,
                    Ok(false) => {}
                    Err(_) => stay += 1,
                }
            } else if let Some(path) = path.strip_prefix(FILES) {
                if self.bring_file(path, file, &foreign) { new_files += 1 } else { stay += 1 }
            }
        }
        let counted = [
            (apps, tr("apps: {count}")),
            (new_files, tr("files: {count}")),
            (stay, tr("left out: {count}")),
        ];
        let counted = counted.into_iter().filter(|(count, _)| *count > 0);
        words.extend(counted.map(|(count, words)| words.replace("{count}", &count.to_string())));
        Ok(if words.is_empty() { tr("nothing new").into() } else { words.join(", ") })
    }

    fn bring_look(&mut self, along: &Along) -> Result<(), OsError> {
        let mut all = json!(self.settings);
        for key in SETTINGS {
            if let Some(value) = along.settings.get(key) {
                all[key] = value.clone();
            }
        }
        let new: Settings = serde_json::from_value(all)?;
        check_sizes(&new)?;
        self.settings = new;
        self.speak();
        self.windows.set_sizes(self.settings.sizes);
        self.save_settings()?;
        let theme = along.theme.as_ref();
        if let Some(theme) = theme.filter(|theme| self.themes.iter().any(|(id, _)| id == *theme)) {
            self.theme = theme.clone();
        }
        self.version += 1;
        Ok(())
    }

    /// Returns whether the drawer has a new app now.
    fn bring_app(
        &mut self,
        id: &str,
        text: &str,
        memory: Option<&str>,
        foreign: &[Source],
        is_limited: bool,
    ) -> Result<bool, OsError> {
        let (mut head, code) = read(text);
        if self.drawer.with_shared_code(code).is_some() {
            return Ok(false);
        }
        let new_id = self.free_app_id(id);
        let (title, may) = self.check_app(&new_id, code)?;
        let mut code = code.to_string();
        // Every computer has its own keys, so a yes counts only where the person said it.
        head.agreed.clear();
        if is_limited {
            code = pin(&code, &may);
            // Anybody can write there that updates come from somebody else.
            head = Head { tags: head.tags, ..Head::default() };
        }
        // It comes from the person, in this window or at the other device.
        let message = Message::new(Actor::Human, "", "os.import_app", Value::Null);
        let label = tr_with("Imported {title}", &[("title", &title)]);
        self.put_in_drawer(&message, &new_id, Some(head.above(&code)), label)?;
        self.mark_app(&new_id, foreign);
        if let Some(memory) = memory.and_then(|text| serde_json::from_str(text).ok()) {
            self.memory.write(&new_id, memory)?;
        }
        Ok(true)
    }

    /// Returns whether there is a new file now.
    pub(crate) fn bring_file(&mut self, path: &str, file: &PackedFile, foreign: &[Source]) -> bool {
        let bytes = match file {
            PackedFile::Text(text) => Some(text.clone().into_bytes()),
            PackedFile::Bytes { base64 } => STANDARD.decode(base64).ok(),
        };
        let is_kept = bytes.is_some_and(|bytes| self.workspace.keep_at(path, &bytes).is_ok());
        if is_kept {
            self.mark_files([path], foreign);
        }
        is_kept
    }

    /// `os.save_settings`: writes the look and the apps to the workspace, as if the window had done it.
    pub(crate) fn save_settings_file(&mut self, message: &Message) -> Result<(), OsError> {
        let mut package = self.pack(Baggage { look: true, apps: true, files: false });
        // People give such a file to others.
        if let Some(along) = &mut package.data {
            along["about_you"] = Value::Null;
        }
        let content = package.to_file()?;
        let command = Command::WriteFile { path: SETTINGS_FILE.into(), content };
        self.submit(
            Request {
                actor: message.actor.clone(),
                window_id: message.window_id.clone(),
                command,
                code_was_patched: false,
                step: None,
                ticket: None,
            },
            &[Capability::FsWrite],
        );
        self.devices.note = tr_with("Saved as {path}", &[("path", &SETTINGS_FILE)]);
        Ok(())
    }

    /// `os.use_settings`: a file that somebody else may have written.
    pub(crate) fn use_settings_file(&mut self, message: &Message) -> Result<(), OsError> {
        let path = message.text("path").unwrap_or(SETTINGS_FILE).to_string();
        let package = Package::read(&self.workspace.read(&path)?)?;
        let words = self.bring(&package, Some(Source::File { path: path.clone() }))?;
        self.devices.note = tr_with("From {name}: {what}", &[("name", &path), ("what", &words)]);
        Ok(())
    }
}

fn app_of(path: &str) -> Option<&str> {
    path.strip_prefix(APPS)?.strip_suffix(".lua").filter(|id| is_safe(id))
}
