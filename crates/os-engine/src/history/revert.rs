//! Which changes of a run can be taken back although others went on after it.
//!
//! A change can't be taken back when somebody else changed the same thing later, because that work
//! would be lost. What was taken back already counts for nobody.

use std::collections::HashSet;
use std::path::{Component, Path};

use os_core::{Actor, AppState, Change, ChangeKind};
use serde_json::Value;

use crate::effects::changed_paths;

/// Why a change can't be taken back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Obstacle {
    /// Somebody else changed the same thing later.
    Changed,
    /// Somebody else closed the window.
    Closed,
    /// There is no copy of what a command changed.
    NoCopy,
    /// It was changed or sent at an outside service.
    Sent,
    /// It didn't work, for example because another program changed the file.
    Failed(String),
}

/// A change of a run that is in effect.
pub(crate) struct Deed<'a> {
    /// Its place among the changes that were given.
    pub index: usize,
    pub change: &'a Change,
    /// `None` when it can be taken back.
    pub obstacle: Option<Obstacle>,
}

/// Whether one of these runs did it. When the person takes something back, that is their own work.
pub(crate) fn is_work_of(runs: &[String], change: &Change) -> bool {
    change.run.as_ref().is_some_and(|run| runs.contains(run))
        && !matches!(change.kind, ChangeKind::Reverted { .. })
}

/// What some runs changed and nobody took back yet, newest first.
pub(crate) fn deeds<'a>(changes: &'a [Change], runs: &[String]) -> Vec<Deed<'a>> {
    let mut deeds = Vec::new();
    // The places of the changes that somebody took back already.
    let mut taken_back = HashSet::new();
    // What stays, and so must not be lost.
    let mut later: Vec<&Change> = Vec::new();
    for (index, change) in changes.iter().enumerate().rev() {
        if let ChangeKind::Reverted { ago, .. } = change.kind {
            taken_back.extend(index.checked_sub(ago));
            continue;
        }
        if taken_back.contains(&index) || happened_by_itself(change) {
            continue;
        }
        if !is_work_of(runs, change) {
            later.push(change);
            continue;
        }
        let in_general = has_no_copy(&change.kind).then_some(Obstacle::NoCopy);
        let obstacle =
            in_general.or_else(|| later.iter().find_map(|later| in_the_way(change, later)));
        // What can't be taken back stays too.
        if obstacle.is_some() {
            later.push(change);
        }
        deeds.push(Deed { index, change, obstacle });
    }
    deeds
}

/// Whether going back over all these changes takes back nothing but what the runs did.
pub(crate) fn are_all_by(runs: &[String], changes: &[Change]) -> bool {
    changes.iter().all(|change| is_work_of(runs, change) || happened_by_itself(change))
}

/// An app that an agent made goes on by itself, such as a clock. Nobody loses work with that.
fn happened_by_itself(change: &Change) -> bool {
    let is_by_itself = match &change.actor {
        Actor::System => true,
        Actor::Agent(name) => *name == change.window_id,
        Actor::Human | Actor::Device(_) | Actor::Remote(_) => false,
    };
    is_by_itself && change.run.is_none() && matches!(change.kind, ChangeKind::App { .. })
}

fn has_no_copy(kind: &ChangeKind) -> bool {
    matches!(kind, ChangeKind::FilesChanged { files, made_folders, gone_folders, .. }
        if files.is_empty() && made_folders.is_empty() && gone_folders.is_empty())
}

/// Why `later`, which stays, doesn't let `change` be taken back.
pub(crate) fn in_the_way(change: &Change, later: &Change) -> Option<Obstacle> {
    use ChangeKind::{
        App, DrawerChanged, Edited, SkillChanged, ThemeChanged, WindowClosed, WindowOpened,
        WindowPlaced,
    };
    let same_window = change.window_id == later.window_id;
    let is_changed = match (&change.kind, &later.kind) {
        (App { .. } | WindowOpened { .. } | WindowPlaced { .. }, WindowClosed { .. })
            if same_window =>
        {
            return Some(Obstacle::Closed);
        }
        (App { before, after }, App { before: old, after: new }) => {
            same_window
                && (before.patches != after.patches && old.patches != new.patches
                    || changes_data(before, after) && changes_data(old, new))
        }
        (WindowOpened { .. }, App { .. }) | (WindowPlaced { .. }, WindowPlaced { .. }) => {
            same_window
        }
        (ThemeChanged { .. }, ThemeChanged { .. }) => true,
        (DrawerChanged { app, .. }, DrawerChanged { app: other, .. })
        | (SkillChanged { skill: app, .. }, SkillChanged { skill: other, .. }) => app == other,
        // Only `way_back` knows whether it is about the same lines, because lines move.
        (Edited { path, .. }, Edited { path: other, .. }) if path == other => false,
        (one, other) => {
            let others = changed_paths(other);
            changed_paths(one).iter().any(|path| others.iter().any(|it| overlap(path, it)))
        }
    };
    is_changed.then_some(Obstacle::Changed)
}

/// Whether the model has changed. New code can add fields, and they come and go with the code.
fn changes_data(before: &AppState, after: &AppState) -> bool {
    match (&before.model, &after.model) {
        (Value::Object(old), Value::Object(new)) if before.patches != after.patches => {
            old.iter().any(|(name, value)| new.get(name) != Some(value))
        }
        (old, new) => old != new,
    }
}

/// What an app is `now`, but without one change. Only the code or only the model goes back when the
/// change was only about that. `None` when the code is not what the change left.
pub(crate) fn without(before: &AppState, after: &AppState, now: &AppState) -> Option<AppState> {
    let mut state = now.clone();
    if before.patches != after.patches {
        if now.patches != after.patches {
            return None;
        }
        state.patches = before.patches.clone();
    }
    if changes_data(before, after) {
        state.model = before.model.clone();
    } else if let (Value::Object(fields), Some(old)) = (&mut state.model, before.model.as_object())
    {
        fields.retain(|name, _| old.contains_key(name) || after.model.get(name).is_none());
    }
    Some(state)
}

/// Whether two paths are the same, or one is in the other.
fn overlap(one: &str, other: &str) -> bool {
    let parts = |path| {
        let parts = Path::new(path).components();
        parts.filter(|part| matches!(part, Component::Normal(_)))
    };
    parts(one).zip(parts(other)).all(|(one, other)| one == other)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn state(model: Value, patches: &[&str]) -> AppState {
        AppState { model, patches: patches.iter().map(|patch| patch.to_string()).collect() }
    }

    #[test]
    fn a_path_is_in_the_way_of_what_is_above_and_below() {
        for (one, other) in [("a.txt", "./a.txt"), ("a/b.txt", "a"), ("a", "a/b/c.txt")] {
            assert!(overlap(one, other) && overlap(other, one), "{one} {other}");
        }
        assert!(!overlap("a/b.txt", "a/c.txt") && !overlap("a", "ab"));
    }

    #[test]
    fn only_the_part_that_a_change_was_about_goes_back() {
        let (old, new) = (state(json!({ "a": 1 }), &[]), state(json!({ "a": 1, "n": 0 }), &["x"]));
        let now = state(json!({ "a": 2, "n": 5 }), &["x"]);
        assert_eq!(without(&old, &new, &now), Some(state(json!({ "a": 2 }), &[])));

        let (old, new) = (state(json!({ "a": 1 }), &[]), state(json!({ "a": 2 }), &[]));
        let now = state(json!({ "a": 2 }), &["y"]);
        assert_eq!(without(&old, &new, &now), Some(state(json!({ "a": 1 }), &["y"])));

        let (old, new) = (state(json!({}), &[]), state(json!({}), &["x"]));
        assert_eq!(without(&old, &new, &state(json!({}), &["x", "y"])), None);
    }
}
