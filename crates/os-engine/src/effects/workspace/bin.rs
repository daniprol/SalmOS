//! What people and agents deleted, for the app Bin: a view of the trash.
//!
//! Undo keeps more things in the same folder, and those are not shown: only it knows what they are for.
//! For each deleted thing, a small file next to it says where it was.

use std::fs;

use os_core::{ChangeKind, OsError, tr, tr_with};
use serde_json::{Value, json};

use super::making::{missing, remove};
use super::{DELETED, TRASH, Workspace, file_error, is_present};
use crate::effects::beneath::Place;
use crate::lua::local_times;

/// How the small file is called: `from-1766765400123`, with the number of the deleted thing.
const FROM: &str = "from";
/// Older versions counted from 1. Larger numbers are the time in milliseconds.
const FIRST_TIME: u64 = 1_000_000_000_000;

impl Workspace {
    fn place_file(&self, number: u64) -> Result<Place, OsError> {
        self.inside(&format!("{TRASH}/{FROM}-{number}"))
    }

    pub(super) fn knows_place(&self, number: u64) -> bool {
        self.place_file(number).is_ok_and(|file| is_present(&file))
    }

    /// Writes down where something was. Without it, it goes back to the top of the workspace.
    pub(super) fn remember_place(&self, number: u64, path: &str) {
        if let Ok(file) = self.place_file(number) {
            let _ = fs::write(file, path);
        }
    }

    /// The latest first.
    pub fn list_bin(&self) -> Result<Value, OsError> {
        let entries = fs::read_dir(&self.trash).into_iter().flatten().flatten();
        let mut found = Vec::new();
        for entry in entries {
            let item = entry.file_name().to_string_lossy().into_owned();
            let (Some((number, _)), Ok(details)) = (parts(&item), entry.metadata()) else {
                continue;
            };
            let path = self.place_of(&item);
            let name = path.rsplit('/').next().unwrap_or_default().to_string();
            let deleted = if number < FIRST_TIME { 0 } else { number };
            let size = if details.is_dir() { 0 } else { details.len() };
            found.push((deleted, name, item, path, details.is_dir(), size));
        }
        found.sort_by(|one, other| other.0.cmp(&one.0).then_with(|| one.1.cmp(&other.1)));
        let times = local_times(&found.iter().map(|it| it.0).collect::<Vec<_>>())?;
        let entries = found.into_iter().zip(times);
        let entries = entries.map(|((ms, name, item, path, is_dir, size), time)| {
            let deleted = if ms == 0 { "" } else { &time };
            json!({ "item": item, "name": name, "path": path, "is_dir": is_dir, "size": size, "deleted": deleted })
        });
        Ok(json!({ "entries": entries.collect::<Vec<_>>() }))
    }

    /// Where something in the bin was.
    pub fn place_of(&self, item: &str) -> String {
        let number = parts(item).map(|(number, _)| number);
        let path = number.and_then(|number| fs::read_to_string(self.place_file(number).ok()?).ok());
        // Nobody but SalmOS writes there, but a path that leads out would be worse than a lost one.
        let path = path.filter(|path| self.find_file(path).is_ok_and(|full| full != self.root));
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

    /// Deletes something in the bin for good. What is gone already is no problem.
    pub fn empty_bin(&self, items: &[String]) -> Result<(), OsError> {
        let mut result = Ok(());
        for item in items {
            let (number, name) = parts(item).ok_or_else(|| missing(TRASH))?;
            let full = self.inside(&format!("{TRASH}/{item}"))?;
            let removed = if is_present(&full) { remove(&full) } else { Ok(()) };
            if removed.is_ok() {
                let _ = self.place_file(number).map(fs::remove_file);
            }
            result =
                result.and(removed.map_err(|error| {
                    file_error(tr("can't delete `{path}`: {error}"), &name, error)
                }));
        }
        result
    }

    /// Only what the bin shows.
    pub(super) fn in_bin(&self, item: &str) -> Result<Place, OsError> {
        parts(item).ok_or_else(|| missing(TRASH))?;
        let full = self.inside(&format!("{TRASH}/{item}"))?;
        if is_present(&full) { Ok(full) } else { Err(missing(TRASH)) }
    }
}

/// The number and the name of something that was deleted: 2 and `plan.txt` for `deleted-2-plan.txt`. `None`
/// for what is there for Undo, and for anything that is no name of a file.
fn parts(item: &str) -> Option<(u64, &str)> {
    let (number, name) = item.strip_prefix(DELETED)?.strip_prefix('-')?.split_once('-')?;
    if name.contains(|c| c == '/' || cfg!(windows) && matches!(c, '\\' | ':')) {
        return None;
    }
    Some((number.parse().ok()?, name))
}

fn name_of(item: &str) -> Option<&str> {
    parts(item).map(|(_, name)| name)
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
