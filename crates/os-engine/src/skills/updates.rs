//! New versions of skills. [`crate::drawer::updates`] looks for them together with those of apps, and in the same way
//! nothing installs itself: the person sees what is different first.

use std::collections::BTreeMap;

use os_core::skill::SKILL_FILE;
use os_core::{Message, OsError, PackageSource, PackedFile, SavedSkill, tr, tr_with};
use serde_json::json;

use super::shelf::bytes_of;
use crate::compare::{compare, shorten};
use crate::desktop::text;
use crate::drawer::updates::UPDATE_READ;
use crate::effects::{Outcome, Request};
use crate::runtime::Runtime;
use crate::wasm::programs::name_of;

/// Before the name of a skill, where there are apps too.
pub(crate) const KEY: &str = "skill:";

pub(crate) fn id_in_key(key: &str) -> Option<&str> {
    key.strip_prefix(KEY)
}

impl Runtime {
    /// Where to look for new versions, by the key of the skill.
    pub(crate) fn skill_addresses(&self) -> Vec<(String, String)> {
        let address = |skill: &SavedSkill| {
            let address = skill.source.as_ref()?.address()?;
            Some((format!("{KEY}{}", skill.id), address.to_string()))
        };
        self.skill_shelf.skills().filter_map(address).collect()
    }

    /// Carries out [`os_core::Command::ReadUpdate`] for a skill. The lines compare all of its texts.
    pub(crate) fn read_skill_update(&mut self, request: Request, id: &str) {
        let source = self.skill_shelf.find(id).and_then(|skill| skill.source.as_ref());
        let address = source.and_then(PackageSource::address).map(String::from);
        let (Some(address), Some(reader), Ok(old)) =
            (address, self.package_reader.clone(), self.skill_shelf.kept(id))
        else {
            let error = OsError::Invalid(tr("this skill can't be updated").into());
            return self.finish(request, Err(error));
        };
        let key = format!("{KEY}{id}");
        self.run_in_background(request, move || {
            let (package, source) = reader(&address)?;
            let lines = shorten(compare(&all_texts(&old.files), &all_texts(&package.files)));
            let payload =
                json!({ "app": key, "package": package, "source": source, "lines": lines });
            Ok(Outcome { msg_type: UPDATE_READ, payload, ..Outcome::default() })
        });
    }

    /// `os.skip_update` for a skill: this version is not offered again, but the next one is.
    pub(crate) fn skip_skill_update(&mut self, message: &Message, id: &str) -> Result<(), OsError> {
        let title = self.own_skill(id)?.title.clone();
        let version = text(message, "version")?;
        let mut kept = self.skill_shelf.kept(id)?;
        kept.note.skipped = version.into();
        let names: [(&str, &dyn std::fmt::Display); 2] = [("title", &title), ("number", &version)];
        let label = tr_with("Skipped version {number} of {title}", &names);
        self.put_skill(message, id, Some(kept), label)
    }
}

/// The instructions first, and then each other file below its name.
pub(crate) fn all_texts(files: &BTreeMap<String, PackedFile>) -> String {
    let head = files.get_key_value(SKILL_FILE);
    let others = files.iter().filter(|(path, _)| *path != SKILL_FILE);
    let mut text = String::new();
    for (path, file) in head.into_iter().chain(others) {
        if path != SKILL_FILE {
            text += &format!("\n=== {path}\n");
        }
        match file {
            PackedFile::Text(words) => text += words,
            PackedFile::Bytes { .. } => {
                let bytes = bytes_of(file);
                text += &format!("({} bytes, SHA-256 {})", bytes.len(), name_of(&bytes));
            }
        }
        if !text.ends_with('\n') {
            text.push('\n');
        }
    }
    text
}
