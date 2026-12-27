//! Finds steps again after others came: the texts of a file before and after a part of the history, and the
//! way back for one change while later ones stay.

use os_core::document::{lines_of, text_of};
use os_core::{Change, ChangeKind, Line, Step};

use crate::effects::changed_paths;
use crate::runtime::Runtime;

/// What a change did to the lines of a file, also when it took back another change. `None` when it is about
/// something else.
fn steps_of(kind: &ChangeKind, path: &str) -> Option<Vec<Step>> {
    match kind {
        ChangeKind::Edited { path: edited, steps } if edited == path => Some(steps.clone()),
        ChangeKind::Reverted { change, .. } => Some(turned(&steps_of(change, path)?)),
        _ => None,
    }
}

/// The steps that take these back.
pub(crate) fn turned(steps: &[Step]) -> Vec<Step> {
    steps.iter().rev().map(Step::turned).collect()
}

/// The steps that take a change back now, although others changed the same file after it. `None` when they
/// changed the same lines, or when nobody knows what they did.
pub(crate) fn way_back(path: &str, steps: &[Step], later: &[Change]) -> Option<Vec<Step>> {
    let mut back = turned(steps);
    for change in later {
        let Some(others) = steps_of(&change.kind, path) else {
            if changed_paths(&change.kind).iter().any(|it| *it == path) {
                return None;
            }
            continue;
        };
        for mut other in others {
            for step in &mut back {
                let moved = step.after(&other)?;
                other = other.after(step)?;
                *step = moved;
            }
        }
    }
    Some(back)
}

impl Runtime {
    /// Changes of single lines, as changes of whole files. So a comparison can say which line it is about, and
    /// shows a file once, however often somebody typed in it. The number is
    /// the place of the change in the history.
    pub(crate) fn with_whole_texts(&self, changes: Vec<(usize, Change)>) -> Vec<Change> {
        let mut done: Vec<Change> = Vec::new();
        let mut paths: Vec<String> = Vec::new();
        for (index, change) in &changes {
            let kind = &change.kind;
            let ChangeKind::Edited { path, .. } = kind else {
                done.push(change.clone());
                continue;
            };
            if paths.contains(path) {
                continue;
            }
            let is_about = |(_, it): &&(usize, Change)| {
                changed_paths(&it.kind).iter().any(|other| *other == path)
            };
            let last = changes.iter().rev().find(is_about).map_or(*index, |(last, _)| *last);
            let kind = match self.texts_of(path, *index, last) {
                Some((before, after)) => {
                    paths.push(path.clone());
                    let (path, made_folder) = (path.clone(), None);
                    ChangeKind::FileWritten { path, before: Some(before), after, made_folder }
                }
                None => kind.clone(),
            };
            done.push(Change { kind, ..change.clone() });
        }
        done
    }

    /// The text of a file before the change `first` and after the change `last`, from how it is now.
    fn texts_of(&self, path: &str, first: usize, last: usize) -> Option<(String, String)> {
        let (text, _) = self.workspace.read_document(path).ok()?;
        let mut lines: Vec<Line> = lines_of(&text);
        let mut after = String::new();
        let changes = self.history.part(first..self.history.position());
        for (index, change) in changes.iter().enumerate().rev() {
            if first + index == last {
                after = text_of(&lines);
            }
            if let Some(steps) = steps_of(&change.kind, path) {
                for step in turned(&steps) {
                    step.apply(&mut lines).ok()?;
                }
            } else if let ChangeKind::FileWritten { path: written, before, .. } = &change.kind
                && written == path
            {
                lines = lines_of(before.as_deref().unwrap_or_default());
            } else if changed_paths(&change.kind).iter().any(|it| *it == path) {
                return None;
            }
        }
        Some((text_of(&lines), after))
    }
}

/// What a text was before these steps.
pub(crate) fn before(text: &str, steps: &[Step]) -> Option<String> {
    let mut lines = lines_of(text);
    turned(steps).iter().try_for_each(|step| step.apply(&mut lines)).ok()?;
    Some(text_of(&lines))
}
