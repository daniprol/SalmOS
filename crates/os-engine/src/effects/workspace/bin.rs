//! What people and agents deleted, for the app Bin: a view of the trash.
//!
//! Undo keeps more things in the same folder, and those are not shown: only it knows what they are for.
//! For each deleted thing, a small file next to it says where it was. The time of that file is when it was
//! deleted.

use std::fs;
use std::path::PathBuf;

use os_core::{ChangeKind, OsError, tr, tr_with};
use serde_json::{Value, json};

use super::making::{missing, remove};
use super::{DELETED, TRASH, Workspace, changed_ms, file_error, is_present};
use crate::lua::local_times;

/// How the small file is called: `from-deleted-1-plan.txt`.
const FROM: &str = "from";

impl Workspace {
    /// Writes down where something was. Without it, it goes back to the top of the workspace.
    pub(super) fn remember_place(&self, path: &str, trash_path: &str) {
        let item = trash_path.rsplit('/').next().unwrap_or_default();
        let _ = fs::write(self.trash.join(format!("{FROM}-{item}")), path);
    }

    /// The latest first.
    pub fn list_bin(&self) -> Result<Value, OsError> {
        let entries = fs::read_dir(&self.trash).into_iter().flatten().flatten();
        let mut found = Vec::new();
        for entry in entries {
            let item = entry.file_name().to_string_lossy().into_owned();
            let (Some(name), Ok(details)) = (name_of(&item), entry.metadata()) else { continue };
            let deleted = fs::metadata(self.trash.join(format!("{FROM}-{item}")));
            let deleted = deleted.map_or(0, |details| changed_ms(&details));
            let size = if details.is_dir() { 0 } else { details.len() };
            found.push((deleted, name.to_string(), item, details.is_dir(), size));
        }
        found.sort_by(|one, other| other.0.cmp(&one.0).then_with(|| one.1.cmp(&other.1)));
        let times = local_times(&found.iter().map(|it| it.0).collect::<Vec<_>>())?;
        let entries = found.into_iter().zip(times).map(|((ms, name, item, is_dir, size), time)| {
            let (path, deleted) = (self.place_of(&item), if ms == 0 { "" } else { &time });
            json!({ "item": item, "name": name, "path": path, "is_dir": is_dir, "size": size, "deleted": deleted })
        });
        Ok(json!({ "entries": entries.collect::<Vec<_>>() }))
    }

    /// Where something in the bin was.
    pub fn place_of(&self, item: &str) -> String {
        let path = fs::read_to_string(self.trash.join(format!("{FROM}-{item}"))).ok();
        // Nobody but SalmOS writes there, but a path that leads out would be worse than a lost one.
        let path = path.filter(|path| self.resolve(path).is_ok_and(|full| full != self.root));
        path.unwrap_or_else(|| name_of(item).unwrap_or(item).into())
    }

    /// Puts something back where it was, or next to what is there now. Returns where.
    pub fn restore(&self, item: &str) -> Result<(String, ChangeKind), OsError> {
        let full = self.in_bin(item)?;
        let path = self.free_name(&self.place_of(item), full.is_dir())?;
        let from = format!("{TRASH}/{item}");
        self.move_to(&from, &path)?;
        Ok((path.clone(), ChangeKind::FileRenamed { path: from, new_path: path }))
    }

    /// Deletes something in the bin for good.
    pub fn empty_bin(&self, items: &[String]) -> Result<(), OsError> {
        let mut result = Ok(());
        for item in items {
            let removed = self.in_bin(item).and_then(|full| {
                remove(&full).map_err(|error| {
                    let name = name_of(item).unwrap_or(item);
                    file_error(tr("can't delete `{path}`: {error}"), &name, error)
                })
            });
            if removed.is_ok() {
                let _ = fs::remove_file(self.trash.join(format!("{FROM}-{item}")));
            }
            result = result.and(removed);
        }
        result
    }

    /// Only what the bin shows.
    pub(super) fn in_bin(&self, item: &str) -> Result<PathBuf, OsError> {
        let full = self.trash.join(item);
        let is_name = !item.contains(['/', '\\', ':']) && name_of(item).is_some();
        if is_name && is_present(&full) { Ok(full) } else { Err(missing(TRASH)) }
    }
}

/// What was deleted, such as `plan.txt` for `deleted-2-plan.txt`. `None` for what is there for Undo.
pub fn name_of(item: &str) -> Option<&str> {
    let (number, name) = item.strip_prefix(DELETED)?.strip_prefix('-')?.split_once('-')?;
    number.parse::<u32>().ok().map(|_| name)
}

/// The things by their names, for a question.
pub fn names_of(items: &[String]) -> Vec<&str> {
    items.iter().map(|item| name_of(item).unwrap_or(item)).collect()
}

/// `plan.txt, ideas.txt and 7 more`.
pub fn few_of(names: &[&str]) -> String {
    const MOST: usize = 8;
    match names.len().checked_sub(MOST) {
        None | Some(0) => names.join(", "),
        Some(more) => tr_with(
            "{names} and {more} more",
            &[("names", &names[..MOST].join(", ")), ("more", &more)],
        ),
    }
}
