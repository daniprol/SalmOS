//! A workspace as one file, `Lisbon trip.salmos`: its windows with what is in them, and its files. Whoever opens
//! it gets a workspace of their own. The two have nothing to do with each other from then on.

use std::collections::{BTreeMap, BTreeSet};

use os_core::package::ENDING;
use os_core::{
    Capability, Command, May, Message, OsError, Package, PackageKind, PackageSource, SavedWindow,
    Source, Version, tr,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::spaces::{folder_of, is_personal_app};
use super::text;
use crate::apps::TALK_ID;
use crate::drawer::{is_safe, read};
use crate::effects::Request;
use crate::lua::pin::pin;
use crate::origin::add_all;
use crate::runtime::Runtime;
use crate::wasm::packages::{packed as packed_program, unpacked};
use crate::wasm::programs::name_of;

/// The files of the workspace in the package. There, `foreign` has their marks by the same path.
const FILES: &str = "files/";
/// The programs of its compiled apps. The code of such an app only names one.
const PROGRAMS: &str = "programs/";
/// Nobody can use more, and each one runs.
const MAX_WINDOWS: usize = 60;

/// What is in [`Package::data`].
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct PackedSpace {
    pub windows: Vec<PackedWindow>,
    /// What is not from the person who packed it: by the id of a window, or by the path of a file.
    pub foreign: BTreeMap<String, Vec<Source>>,
}

#[derive(Serialize, Deserialize)]
pub(crate) struct PackedWindow {
    pub title: String,
    #[serde(flatten)]
    pub saved: SavedWindow,
}

impl PackedSpace {
    pub fn of(package: &Package) -> Result<PackedSpace, OsError> {
        if package.kind != PackageKind::Space {
            return Err(OsError::Invalid(tr("there is no workspace in it").into()));
        }
        package.fits()?;
        let mut packed: PackedSpace =
            serde_json::from_value(package.data.clone().unwrap_or_else(|| json!({})))?;
        // Windows about the whole computer don't come from somebody else.
        packed.windows.retain(|PackedWindow { saved, .. }| {
            is_safe(&saved.app_id) && (saved.source.is_some() || !is_personal_app(&saved.app_id))
        });
        packed.windows.truncate(MAX_WINDOWS);
        Ok(packed)
    }
}

/// The programs of the compiled apps in a workspace.
pub(crate) fn programs_in(package: &Package) -> impl Iterator<Item = Result<Vec<u8>, OsError>> {
    let programs = package.files.iter().filter(|(name, _)| name.starts_with(PROGRAMS));
    programs.filter_map(|(_, file)| unpacked(file))
}

/// How many files of the person are in a workspace.
pub(crate) fn count_files(package: &Package) -> usize {
    package.files.keys().filter(|name| name.starts_with(FILES)).count()
}

impl Runtime {
    /// `os.save_space`: writes the file, as if the window that asked for it had done it.
    pub(super) fn save_space(&mut self, message: &Message) -> Result<(), OsError> {
        let id = text(message, "id")?;
        let space = self.space(id).filter(|space| space.host.is_none()).cloned();
        let space =
            space.ok_or_else(|| OsError::Invalid(format!("there is no workspace `{id}` here")))?;
        let mut packed = PackedSpace::default();
        let windows = space.windows.iter().filter_map(|id| self.windows.get(id));
        for window in windows.filter(|it| it.app_id != TALK_ID || message.payload["talk"] == true) {
            packed.foreign.insert(window.id.clone(), self.marks.of_window(&window.id));
            // What went wrong here helps nobody else.
            let saved = SavedWindow { error: None, ..window.save() };
            packed.windows.push(PackedWindow { title: window.title(), saved });
        }
        let mut files = BTreeMap::new();
        if message.payload["files"] == true {
            let folder = folder_of(&space).unwrap_or_default();
            let left_out = self.pack_files(&folder, FILES, &mut files, &mut packed.foreign);
            if left_out > 0 {
                let words = tr("The files of this workspace are too large for one file");
                return Err(OsError::Invalid(words.into()));
            }
        }
        packed.foreign.retain(|_, sources| !sources.is_empty());
        for code in packed.windows.iter().filter_map(|window| window.saved.source.as_ref()) {
            if let Some(program) = self.drawer.programs().read(read(code).1).transpose()? {
                files.insert(format!("{PROGRAMS}{}", name_of(&program)), packed_program(&program));
            }
        }
        let package = Package {
            id: "workspace".into(),
            name: space.name.clone(),
            version: "1".into(),
            kind: PackageKind::Space,
            needs: Version::own().to_string(),
            data: Some(json!(packed)),
            files,
            ..Package::default()
        };
        let path = format!("{}{ENDING}", space.name);
        self.submit(
            Request {
                actor: message.actor.clone(),
                window_id: message.window_id.clone(),
                command: Command::WriteFile { path, content: package.to_file()? },
                code_was_patched: false,
                step: None,
                ticket: None,
            },
            &[Capability::FsWrite],
        );
        Ok(())
    }

    /// `os.open_space`: makes a workspace out of a package that the person has looked at. Everything in it is
    /// somebody else's for an agent, and its apps get no more than the person saw.
    pub(super) fn open_space(&mut self, message: &Message) -> Result<(), OsError> {
        let package: Package = serde_json::from_value(message.payload["package"].clone())?;
        let source: PackageSource = serde_json::from_value(message.payload["source"].clone())?;
        let packed = PackedSpace::of(&package)?;
        for program in programs_in(&package) {
            self.drawer.programs().keep(&program?)?;
        }
        let marks = self.marks_of_package(&source);
        let id = self.make_space(&self.free_space_name(&package.name))?;
        let folder = self.space(&id).and_then(folder_of).unwrap_or_default();
        let marks_of = |name: &str| {
            let mut all = marks.clone();
            add_all(&mut all, packed.foreign.get(name).cloned().unwrap_or_default());
            all
        };
        for (name, file) in &package.files {
            if let Some(path) = name.strip_prefix(FILES) {
                self.bring_file(&format!("{folder}/{path}"), file, &marks_of(name));
            }
        }
        self.go_to(Some(id.clone()));
        let new_ids = self.ids_for(&packed.windows);
        let has_talk = packed.windows.iter().any(|window| window.saved.app_id == TALK_ID);
        for PackedWindow { mut saved, .. } in packed.windows {
            let marks = marks_of(&saved.id);
            let Some(new_id) = new_ids.get(&saved.id) else { continue };
            saved.id = new_id.clone();
            if let Some(view) = &mut saved.view_of {
                let Some(main) = new_ids.get(&view.window) else { continue };
                view.window = main.clone();
            }
            if saved.app_id == TALK_ID && saved.source.is_none() {
                move_talk(&mut saved.state.model, &id, &new_ids);
            }
            if let Some(code) = &mut saved.source {
                let may = self.check_app(&saved.app_id, code).map(|(_, may)| may);
                *code = pin(read(code).1, &may.unwrap_or_default());
            }
            saved.memory = saved.memory.map(|_| self.memory_name(&saved.app_id));
            if let Some(space) = self.spaces.iter_mut().find(|space| space.id == id) {
                space.windows.push(new_id.clone());
            }
            self.reopen(saved, &[])?;
            self.mark_window(new_id, &marks);
            self.tell_about_files(new_id);
        }
        if has_talk { Ok(()) } else { self.open_talk(&id, message) }
    }

    /// `Lisbon trip`, or `Lisbon trip 2` when there is one already.
    fn free_space_name(&self, wanted: &str) -> String {
        let cleaned = super::spaces::clean_name(wanted);
        let mut names = (1..).map(|number| match number {
            1 => cleaned.clone(),
            _ => format!("{cleaned} {number}"),
        });
        // Its old folder may be there, with files that belong to something else.
        names.find(|name| self.is_free_name(name)).unwrap_or(cleaned)
    }

    /// The ids that the windows get here, by their old ones.
    fn ids_for(&self, windows: &[PackedWindow]) -> BTreeMap<String, String> {
        let mut taken = BTreeSet::new();
        let ids = windows.iter().map(|PackedWindow { saved, .. }| {
            let was_used = |id: &str| self.history.knows_window(id) || taken.contains(id);
            let id = self.windows.free_id(&saved.app_id, was_used);
            taken.insert(id.clone());
            (saved.id.clone(), id)
        });
        ids.collect()
    }
}

/// The talk knows its workspace, and the windows of its cards.
fn move_talk(model: &mut Value, space: &str, new_ids: &BTreeMap<String, String>) {
    model["space"] = space.into();
    for line in model["lines"].as_array_mut().into_iter().flatten() {
        if let Some(new_id) = line["card"].as_str().and_then(|id| new_ids.get(id)) {
            line["card"] = new_id.as_str().into();
        }
    }
}

/// What the apps of a workspace may do that are not those of SalmOS, all in one list.
pub(crate) fn may_of_all(mays: impl IntoIterator<Item = May>) -> May {
    let mut words: Vec<String> = Vec::new();
    for word in mays.into_iter().flat_map(|may| may.words()) {
        if !words.contains(&word) {
            words.push(word);
        }
    }
    May::from_words(words.iter().map(String::as_str))
}
