//! The rows of the page with the changes of a copy: mostly one for each file, and one for a folder that has too many.

use std::collections::{BTreeMap, BTreeSet};

use os_core::{BranchChange, BranchFile, DiffKind, DiffLine, tr, tr_with};

use super::compare::Difference;
use crate::compare;
use crate::origin::PACKAGES;

/// Nobody looks at more files than this one by one. With more, those of a folder are one row with a list of names.
const MAX_FILES: usize = 500;

/// What each row is about. With too many rows, the innermost folders become one row each, and then those around them. What
/// needs a decision and what can start programs always keeps a row of its own, and so do the folders around it: whoever leaves a
/// folder leaves all that is in it.
pub fn rows_of<'a>(differences: &'a [Difference]) -> BTreeMap<&'a str, Vec<&'a Difference>> {
    let mut rows: BTreeMap<&str, Vec<&Difference>> = BTreeMap::new();
    for it in differences {
        rows.entry(folded_path(&it.path)).or_default().push(it);
    }
    let is_alone = |path: &str, all: &[&Difference]| {
        all.iter().any(|it| it.is_conflict) || path.split('/').any(|name| name == ".git")
    };
    let alone = rows.iter().filter(|(path, all)| is_alone(path, all));
    let open: BTreeSet<&str> = alone.flat_map(|(path, _)| folders_around(path)).collect();
    let depth = |path: &str| path.split('/').count();
    let deepest = rows.keys().map(|path| depth(path)).max().unwrap_or_default();
    for most in (1..deepest).rev() {
        if rows.len() <= MAX_FILES {
            break;
        }
        let mut folded: BTreeMap<&str, Vec<&Difference>> = BTreeMap::new();
        for (path, all) in rows {
            let folder = folders_around(path).find(|folder| depth(folder) <= most);
            let folder = folder.filter(|it| depth(path) > most && !open.contains(it));
            folded.entry(folder.unwrap_or(path)).or_default().extend(all);
        }
        // A file that is alone in its folder still shows its lines.
        let name = |(path, all): (_, Vec<&'a Difference>)| match all[..] {
            [it] => (folded_path(&it.path), all),
            _ => (path, all),
        };
        rows = folded.into_iter().map(name).collect();
    }
    rows
}

/// The folders that a path is in, the innermost first.
fn folders_around(path: &str) -> impl Iterator<Item = &str> {
    path.rmatch_indices('/').map(|(end, _)| &path[..end])
}

pub fn folder_row(path: &str, all: &[&Difference], room: &mut usize) -> BranchFile {
    let first = all[0].change;
    let is_usual = folded_path(&all[0].path) == path;
    // Nobody reads the names in a folder with packages.
    let mut lines =
        if is_usual { Vec::new() } else { all.iter().map(|it| name_line(it)).collect() };
    if lines.len() > *room {
        lines = vec![too_much()];
    }
    *room -= lines.len().min(*room);
    let is_one_kind = all.iter().all(|it| it.change == first);
    BranchFile {
        path: path.into(),
        change: if is_one_kind { first } else { BranchChange::Changed },
        was: None,
        files: all.iter().filter(|it| !it.is_folder).count(),
        is_folder: true,
        is_conflict: all.iter().any(|it| it.is_conflict),
        lines_added: 0,
        lines_removed: 0,
        lines,
    }
}

fn name_line(it: &Difference) -> DiffLine {
    let kind = match it.change {
        BranchChange::Added => DiffKind::Added,
        BranchChange::Removed => DiffKind::Removed,
        BranchChange::Changed => DiffKind::Same,
    };
    let was = it.was.as_ref().map(|was| tr_with("was {path}", &[("path", was)]));
    let was = was.map(|was| format!(" ({was})")).unwrap_or_default();
    compare::line(kind, format!("{}{was}", it.path))
}

pub fn too_much() -> DiffLine {
    compare::line(DiffKind::Skipped, tr("There is too much to show it all here").into())
}

/// What git writes for itself with every commit.
const OF_GIT: [&str; 11] = [
    "objects",
    "refs",
    "logs",
    "modules",
    "worktrees",
    "index",
    "HEAD",
    "ORIG_HEAD",
    "FETCH_HEAD",
    "COMMIT_EDITMSG",
    "packed-refs",
];
/// What can make git run a program, or tells it to look for these elsewhere. A project in a project has them too, such as
/// in `.git/modules/lib/config`.
const STARTS_PROGRAMS: [&str; 5] = ["hooks", "config", "config.worktree", "commondir", "gitdir"];

/// `web/node_modules/left-pad/index.js` becomes `web/node_modules`. Most paths stay as they are, and so does what is
/// special in the folder of git.
fn folded_path(path: &str) -> &str {
    if let Some((_, inside)) = format!("/{path}").split_once("/.git/") {
        let is_usual = inside.split('/').next().is_some_and(|name| OF_GIT.contains(&name));
        // Some disks don't tell large letters from small ones.
        let starts = |name: &str| STARTS_PROGRAMS.contains(&&*name.to_lowercase());
        if !is_usual || inside.split('/').any(starts) {
            return path;
        }
    }
    let mut end = 0;
    for name in path.split('/') {
        end += name.len();
        if name == ".git" || PACKAGES.contains(&name) {
            return &path[..end];
        }
        end += 1;
    }
    path
}
