//! Undo and redo of a shell command: exchanges the files that it left for the copies from before it.

use std::fs;

use os_core::{ChangeKind, FileSwap, FileVersion, OsError, tr, tr_with};

use super::{RUNNING, modified, no_copies, number_of};
use crate::effects::workspace::{Workspace, is_present};

impl Workspace {
    /// Exchanges what a command left for what was there before, or the other way round. Does
    /// nothing at all when something else has changed one of the files since.
    pub(in crate::effects) fn swap(&self, change: &ChangeKind, back: bool) -> Result<(), OsError> {
        let ChangeKind::FilesChanged { files, missed, made_folders, gone_folders } = change else {
            return Ok(());
        };
        if back && *change == no_copies() {
            let text = tr("there are no copies of what the command changed, so it stays as it is");
            return Err(OsError::File(text.into()));
        }
        let sides = |file: &FileSwap| {
            let (before, after) = (file.before.clone(), file.after.clone());
            if back { (after, before) } else { (before, after) }
        };
        let (new, old) =
            if back { (made_folders, gone_folders) } else { (gone_folders, made_folders) };
        for file in files {
            let (from, to) = sides(file);
            let in_the_way = self.inside(&file.path)?.is_dir() && !new.contains(&file.path);
            if in_the_way || !self.is_still(&file.path, from.as_ref())? {
                let text =
                    tr_with("`{path}` was changed by something else", &[("path", &file.path)]);
                return Err(OsError::File(text));
            }
            if let Some(to) = to
                && !is_present(&self.inside(&to.kept)?)
            {
                return Err(OsError::File(tr_with(
                    "the copy of `{path}` is gone",
                    &[("path", &file.path)],
                )));
            }
        }
        for file in files {
            if let (Some(from), _) = sides(file) {
                self.move_to(&file.path, &from.kept)?;
            }
        }
        // The inner folders are after the outer ones. One with something else in it stays.
        for folder in new.iter().rev() {
            let _ = fs::remove_dir(self.inside(folder)?);
        }
        for folder in old {
            let full = self.inside(folder)?;
            fs::create_dir_all(full).map_err(|error| {
                OsError::File(tr_with(
                    "can't make `{folder}`: {error}",
                    &[("folder", &folder), ("error", &error)],
                ))
            })?;
        }
        for file in files {
            if let (_, Some(to)) = sides(file) {
                self.move_to(&to.kept, &file.path)?;
            }
        }
        if back && !missed.is_empty() {
            let text = tr_with(
                "there is no copy of {path}, so it stays as it is",
                &[("path", &missed.join(", "))],
            );
            return Err(OsError::File(text));
        }
        Ok(())
    }

    /// The text of one side of a [`FileSwap`], wherever it is now. `None` when it is not a text
    /// or not there any more.
    pub fn text_of(&self, path: &str, version: Option<&FileVersion>) -> Option<String> {
        let Some(version) = version else { return Some(String::new()) };
        let is_it = |path: &&str| self.is_still(path, Some(version)).unwrap_or(false);
        self.text_at([path, &version.kept].into_iter().find(is_it)?).ok().flatten()
    }

    /// Whether this version is at a path, or nothing but maybe a folder for `None`.
    fn is_still(&self, path: &str, version: Option<&FileVersion>) -> Result<bool, OsError> {
        let full = self.inside(path)?;
        let details = fs::symlink_metadata(&full).ok().filter(|it| !it.is_dir());
        let (Some(details), Some(version)) = (&details, version) else {
            return Ok(details.is_none() && version.is_none());
        };
        let is_same = || version.content.is_some() && version.content == number_of(&full);
        Ok(details.len() == version.size && (modified(details) == version.modified || is_same()))
    }

    /// Removes the copies that were made for a command when SalmOS crashed.
    pub(in crate::effects) fn clean_up(&self) {
        let entries = fs::read_dir(self.trash()).into_iter().flatten().flatten();
        for entry in entries {
            if entry.file_name().to_string_lossy().starts_with(&format!("{RUNNING}-")) {
                let _ = fs::remove_dir_all(entry.path());
            }
        }
    }
}
