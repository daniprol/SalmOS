//! Keeps a document on this screen right while the desktop is behind, and while others change it.

use std::borrow::Cow;
use std::collections::HashMap;
use std::ops::Range;

use os_core::{Desktop, Edit, Line, Seen, Selection, Spot, Step, UiNode};

use crate::ui::events::{Controller, PATIENCE_MS, Scene, find};
use crate::ui::layout::DocumentView;
use crate::ui::view_state::WidgetKey;

/// Steps that the desktop doesn't have yet.
pub struct TypedLines {
    id: WidgetKey,
    path: String,
    /// The version that the desktop had when we last looked.
    version: u64,
    /// Oldest first.
    pending: Vec<Step>,
    at_ms: u64,
}

/// What a widget showed when we last looked.
#[derive(Default)]
pub struct Known {
    path: String,
    /// Without colors.
    seen: Seen,
    /// What its app wanted to show.
    show: Option<Selection>,
    /// Where the person was in the other documents that this widget had.
    left: HashMap<String, DocumentView>,
    /// The selection that the OS knows.
    pub told: Selection,
    /// The lines that the OS was asked for.
    pub asked: Option<Range<usize>>,
}

/// The lines `gone` lines from `at` on were replaced by `added` others.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Change {
    at: usize,
    gone: usize,
    added: usize,
}

impl Controller {
    /// Puts what was typed, but is not in the desktop yet, into a copy of it.
    pub(in crate::ui::events) fn with_typed_lines<'d>(
        &mut self,
        desktop: Cow<'d, Desktop>,
        now_ms: u64,
    ) -> Cow<'d, Desktop> {
        let Some(typed) = &mut self.typed_lines else { return desktop };
        let seen = match find::node(&desktop, &typed.id) {
            Some(UiNode::Document { path, seen: Some(seen), .. })
                if *path == typed.path && now_ms < typed.at_ms + PATIENCE_MS =>
            {
                seen
            }
            _ => {
                self.typed_lines = None;
                return desktop;
            }
        };
        if seen.version != typed.version {
            typed.version = seen.version;
            forget_done(&mut typed.pending, seen);
        }
        if typed.pending.is_empty() {
            self.typed_lines = None;
            return desktop;
        }
        let mut mine = desktop.into_owned();
        let mut windows = mine.windows.iter_mut();
        let window = windows.find(|window| window.id() == Some(&typed.id.window));
        if let Some(seen) = window.and_then(|it| find::document_mut(it, &typed.id.widget)) {
            // One that doesn't fit is on its way, and the OS will find its place.
            typed.pending.iter().take_while(|step| seen.apply(step)).for_each(drop);
        }
        Cow::Owned(mine)
    }

    /// Shows a step before the desktop has it.
    pub(super) fn show_step(
        &mut self,
        id: &WidgetKey,
        seen: &Seen,
        step: &Step,
        selection: Selection,
        scene: Scene,
    ) {
        let Some(UiNode::Document { path, .. }) = find::node(scene.desktop, id) else { return };
        let typed = self.typed_lines.take().filter(|it| it.id == *id && it.path == *path);
        let mut typed = typed.unwrap_or_else(|| TypedLines {
            id: id.clone(),
            path: path.clone(),
            version: seen.version,
            pending: Vec::new(),
            at_ms: 0,
        });
        typed.pending.push(step.clone());
        typed.at_ms = scene.now_ms;
        self.typed_lines = Some(typed);
        if let Some(known) = self.known_documents.get_mut(id) {
            // So this is no news at the next look.
            known.seen.apply(step);
            known.told = selection;
        }
    }

    /// Others change a document too, and the caret and the lines on the screen stay where they are in the
    /// text. Another document in the same widget starts where the person left it.
    pub(in crate::ui::events) fn follow_documents(&mut self, desktop: &Desktop) {
        self.known_documents.retain(|id, _| find::node(desktop, id).is_some());
        let mut found = Vec::new();
        for window in &desktop.windows {
            add_documents(window, window.id().unwrap_or_default(), &mut found);
        }
        let mut is_news = false;
        for (id, path, show, seen) in found {
            is_news |= self.follow_document(id, path, show, seen, desktop);
        }
        if is_news {
            self.goes_to_change = false;
        }
    }

    /// Returns whether its text is another one now.
    fn follow_document(
        &mut self,
        id: WidgetKey,
        path: &str,
        show: Option<Selection>,
        seen: &Seen,
        desktop: &Desktop,
    ) -> bool {
        let is_new = !self.known_documents.contains_key(&id);
        let known = self.known_documents.entry(id.clone()).or_default();
        let view = self.view.documents.entry(id.clone()).or_default();
        let mut is_news = false;
        if known.path != path {
            let before = std::mem::replace(&mut known.path, path.into());
            known.left.insert(before, *view);
            // A window that comes back has its view, but nothing else is known about it.
            if !is_new {
                *view = known.left.remove(path).unwrap_or_default();
            }
            (known.show, known.asked) = (None, None);
            known.told = Selection::default();
            known.seen = without_colors(seen);
        } else if !is_same(&known.seen, seen) {
            if let Some(change) = change(&known.seen, seen) {
                is_news = true;
                let caret = change.end(&known.seen, seen);
                let moved = |spot| change.moved(spot, &known.seen, seen);
                view.selection =
                    Selection { from: moved(view.selection.from), to: moved(view.selection.to) };
                if (view.place.line, view.place.above) != (0, 0) {
                    view.place.line = change.moved_line(view.place.line);
                }
                if self.goes_to_change && self.view.focus.as_ref() == Some(&id) {
                    (view.selection, view.shows_caret) = (Selection::caret(caret), true);
                }
            }
            known.seen = without_colors(seen);
        }
        if show != known.show {
            known.show = show;
            if let Some(show) = show {
                (view.selection, view.shows_caret) = (show, true);
            }
        }
        // Whoever opens a file wants to work in it, unless they are busy with something else.
        let is_free = self.question.is_none() && self.view.focus.is_none();
        if is_new && is_free && desktop.focused.as_deref() == Some(&id.window) {
            self.view.focus = Some(id);
        }
        is_news
    }
}

/// Forgets the steps that the desktop has now, and all of them when somebody else changed their lines.
fn forget_done(pending: &mut Vec<Step>, seen: &Seen) {
    let is_done = |step: &Step| {
        let Step::Lines { at, new, .. } = step;
        seen.has(*at, new)
    };
    let is_next = |step: &Step| {
        let Step::Lines { at, old, .. } = step;
        seen.has(*at, old)
    };
    match pending.iter().rposition(is_done) {
        Some(last) => drop(pending.drain(..=last)),
        None if pending.first().is_some_and(is_next) => {}
        None => pending.clear(),
    }
}

fn add_documents<'n>(
    node: &'n UiNode,
    window: &str,
    found: &mut Vec<(WidgetKey, &'n str, Option<Selection>, &'n Seen)>,
) {
    if let UiNode::Document { id, path, show, seen: Some(seen), .. } = node {
        found.push((WidgetKey::new(window, id), path, *show, seen));
    }
    node.children().into_iter().for_each(|child| add_documents(child, window, found));
}

fn is_same(a: &Seen, b: &Seen) -> bool {
    (a.first, a.total) == (b.first, b.total) && a.lines == b.lines
}

fn without_colors(seen: &Seen) -> Seen {
    Seen { lines: seen.lines.clone(), colors: Vec::new(), problem: String::new(), ..*seen }
}

/// What changed between two looks. `None` when the widget only got other lines of the same text.
fn change(old: &Seen, new: &Seen) -> Option<Change> {
    // The OS keeps the same lines in the widget when others come or go above them.
    let more = new.total as isize - old.total as isize;
    if new.first as isize - old.first as isize == more && more != 0 {
        let gone = more.min(0).unsigned_abs();
        let at = old.first.min(new.first);
        return Some(Change { at, gone, added: more.max(0).unsigned_abs() });
    }
    let start = old.first.max(new.first);
    let end = |seen: &Seen| seen.first + seen.lines.len();
    let same = |at: usize, now: usize| old.line(at).is_some_and(|it| Some(it) == new.line(now));
    let at = (start..end(old).min(end(new))).find(|at| !same(*at, *at));
    let at = at.unwrap_or(end(old).min(end(new)));
    // The text after the change, from the last line that both have.
    let mut last = end(old).min(end(new).saturating_add_signed(-more));
    let least = at.max(at.saturating_add_signed(-more));
    while last > least && same(last - 1, (last - 1).saturating_add_signed(more)) {
        last -= 1;
    }
    let last = last.max(least);
    let change = Change { at, gone: last - at, added: last.saturating_add_signed(more) - at };
    (change.gone != 0 || change.added != 0).then_some(change)
}

impl Change {
    fn moved_line(&self, line: usize) -> usize {
        match line {
            _ if line < self.at => line,
            _ if line >= self.at + self.gone => line - self.gone + self.added,
            _ => line.min(self.at + self.added.saturating_sub(1)),
        }
    }

    fn moved(&self, spot: Spot, old: &Seen, new: &Seen) -> Spot {
        let line = self.moved_line(spot.line);
        let is_inside = (self.at..self.at + self.gone).contains(&spot.line);
        let texts = old.line(spot.line).zip(new.line(line)).filter(|_| is_inside);
        let letter = texts.map_or(spot.letter, |(old, new)| {
            Edit::between(&old.text, &new.text).moved_caret(spot.letter)
        });
        Spot { line, letter }
    }

    /// Where the changed text ends, for whoever took back a change.
    fn end(&self, old: &Seen, new: &Seen) -> Spot {
        if self.added == 0 {
            return Spot { line: self.at.min(new.total.saturating_sub(1)), letter: 0 };
        }
        let line = self.at + self.added - 1;
        let text = |line: Option<&Line>| line.map_or(String::new(), |line| line.text.clone());
        let now = text(new.line(line));
        let letter = match self.gone {
            0 => now.chars().count(),
            gone => {
                let edit = Edit::between(&text(old.line(self.at + gone - 1)), &now);
                edit.at + edit.added.len()
            }
        };
        Spot { line, letter }
    }
}

#[cfg(test)]
mod tests {
    use os_core::document::lines_of;

    use super::*;

    fn seen(first: usize, text: &str, total: usize) -> Seen {
        Seen { first, lines: lines_of(text), total, ..Seen::default() }
    }

    #[test]
    fn a_change_is_found_in_the_lines_that_both_looks_have() {
        let old = seen(0, "a\nb\nc", 3);
        let found = |new: &Seen| change(&old, new).map(|it| (it.at, it.gone, it.added));
        assert_eq!(found(&old), None);
        assert_eq!(found(&seen(0, "a\nx\nb\nc", 4)), Some((1, 0, 1)));
        assert_eq!(found(&seen(0, "a\nc", 2)), Some((1, 1, 0)));
        assert_eq!(found(&seen(0, "a\nx\ny\nc", 4)), Some((1, 1, 2)));
        assert_eq!(found(&seen(0, "a\nb\nc\nd", 4)), Some((3, 0, 1)));
        assert_eq!(found(&seen(0, "a\na\nb\nc", 4)), Some((1, 0, 1)));
    }

    #[test]
    fn a_part_of_a_long_document_can_move_and_change() {
        let old = seen(10, "a\nb\nc\nd", 100);
        let found = |new: &Seen| change(&old, new).map(|it| (it.at, it.gone, it.added));
        // It scrolled.
        assert_eq!(found(&seen(12, "c\nd\ne\nf", 100)), None);
        // Two lines came far above it, and then in the middle of it.
        assert_eq!(found(&seen(12, "a\nb\nc\nd", 102)), Some((10, 0, 2)));
        assert_eq!(found(&seen(10, "a\nx\ny\nb", 102)), Some((11, 0, 2)));
        assert_eq!(found(&seen(10, "a\nc\nd\ne", 99)), Some((11, 1, 0)));
    }

    #[test]
    fn a_caret_stays_at_its_letter() {
        let (old, new) = (seen(0, "a\nsome words\nc", 3), seen(0, "new\na\nsome words\nc", 4));
        let it = change(&old, &new).unwrap();
        let spot = |line, letter| Spot { line, letter };
        assert_eq!(it.moved(spot(1, 3), &old, &new), spot(2, 3));
        let new = seen(0, "a\nsome more words\nc", 3);
        let it = change(&old, &new).unwrap();
        assert_eq!(it.moved(spot(1, 7), &old, &new), spot(1, 12));
        assert_eq!(it.moved(spot(1, 2), &old, &new), spot(1, 2));
        assert_eq!(it.end(&old, &new), spot(1, 10));
    }
}
