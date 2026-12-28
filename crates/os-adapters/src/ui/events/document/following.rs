//! Keeps a document on this screen right while the desktop is behind, and while others change it.

use std::borrow::Cow;
use std::collections::HashMap;
use std::ops::Range;

use os_core::{Desktop, Seen, Selection, Spot, Step, UiNode};

use super::changes::change;
use crate::ui::events::{Controller, PATIENCE_MS, Scene, find};
use crate::ui::layout::DocumentView;
use crate::ui::view_state::WidgetKey;

/// The path of a document, and the name of its sheet.
type SheetPlace = (String, String);

/// Steps that the desktop doesn't have yet.
pub struct TypedLines {
    id: WidgetKey,
    path: String,
    sheet: String,
    /// The version that the desktop had when we last looked.
    version: u64,
    /// Oldest first.
    pending: Vec<Step>,
    at_ms: u64,
}

/// What a widget showed when we last looked.
#[derive(Default)]
pub struct Known {
    /// Its path and the sheet of a book.
    place: SheetPlace,
    /// Without colors.
    seen: Seen,
    /// What its app wanted to show.
    show: Option<Selection>,
    /// Where the person was in the other documents and sheets that this widget had.
    left: HashMap<SheetPlace, DocumentView>,
    /// The selection that the OS knows. `None` when it has to hear it in any case.
    pub told: Option<Selection>,
    /// The lines that the OS was asked for.
    pub asked: Option<Range<usize>>,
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
            Some(UiNode::Document { path, sheet, seen: Some(seen), .. })
                if (path, sheet) == (&typed.path, &typed.sheet)
                    && now_ms < typed.at_ms + PATIENCE_MS =>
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
        let node = find::node(scene.desktop, id);
        let Some(UiNode::Document { path, sheet, .. }) = node else { return };
        let is_there = |it: &TypedLines| (&it.id, &it.path, &it.sheet) == (id, path, sheet);
        let typed = self.typed_lines.take().filter(is_there);
        let mut typed = typed.unwrap_or_else(|| TypedLines {
            id: id.clone(),
            path: path.clone(),
            sheet: sheet.clone(),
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
            known.told = Some(selection);
        }
    }

    /// Others change a document too, and the caret and the lines on the screen stay where they are in the
    /// text. Another document in the same widget starts where the person left it.
    ///
    /// `had_keyboard` is maybe gone now, such as the line for the words to find.
    pub(in crate::ui::events) fn follow_documents(
        &mut self,
        desktop: &Desktop,
        had_keyboard: Option<&WidgetKey>,
    ) {
        self.known_documents.retain(|id, _| find::node(desktop, id).is_some());
        let mut found = Vec::new();
        for window in &desktop.windows {
            add_documents(window, window.id().unwrap_or_default(), &mut found);
        }
        let mut is_news = false;
        let left_window = had_keyboard.filter(|_| self.view.focus.is_none());
        for (id, place, show, seen) in found {
            let is_left = left_window.is_some_and(|key| key.window == id.window);
            is_news |= self.follow_document(id, place, show, seen, is_left, desktop);
        }
        if is_news {
            self.goes_to_change = false;
        }
    }

    /// `is_left`: what had the keyboard in its window is gone. Returns whether its text is another one now.
    fn follow_document(
        &mut self,
        id: WidgetKey,
        place: SheetPlace,
        show: Option<Selection>,
        seen: &Seen,
        is_left: bool,
        desktop: &Desktop,
    ) -> bool {
        let is_new = !self.known_documents.contains_key(&id);
        let known = self.known_documents.entry(id.clone()).or_default();
        let view = self.view.documents.entry(id.clone()).or_default();
        let mut is_news = false;
        if known.seen.table.as_ref().map(|table| &table.columns)
            != seen.table.as_ref().map(|table| &table.columns)
        {
            // The document has them now.
            self.view.widths.remove(&id);
        }
        if known.place != place {
            self.view.cell.take_if(|cell| cell.key == id);
            // The app wants to know where the person is in another sheet of the same book.
            let is_other_sheet = !is_new && known.place.0 == place.0;
            let left = known.left.remove(&place);
            let before = std::mem::replace(&mut known.place, place);
            known.left.insert(before, *view);
            // A window that comes back has its view, but nothing else is known about it.
            if !is_new {
                *view = left.unwrap_or_default();
            }
            (known.show, known.asked) = (None, None);
            known.told = (!is_other_sheet).then(Selection::default);
            known.seen = without_colors(seen);
        } else if !is_same(&known.seen, seen) {
            if let Some(change) = change(&known.seen, seen) {
                is_news = true;
                let caret = change.end(&known.seen, seen);
                let moved = |spot| change.moved(spot, &known.seen, seen);
                view.selection =
                    Selection { from: moved(view.selection.from), to: moved(view.selection.to) };
                if let Some(cell) = self.view.cell.as_mut().filter(|cell| cell.key == id) {
                    cell.at = moved(cell.at);
                }
                if (view.place.line, view.place.above) != (0, 0) {
                    view.place.line = change.moved_line(view.place.line);
                }
                if self.goes_to_change && self.view.focus.as_ref() == Some(&id) {
                    (view.selection, view.shows_caret) = (Selection::caret(caret), true);
                }
            }
            known.seen = without_colors(seen);
        }
        // A place below the end is the last line. Before the text is here, nobody knows where that is.
        let last = seen.total.saturating_sub(1);
        let within = |spot: Spot| Spot { line: spot.line.min(last), ..spot };
        let show = show.filter(|_| seen.total > 0);
        let show = show.map(|it| Selection { from: within(it.from), to: within(it.to) });
        let goes_there = show != known.show && show.is_some();
        known.show = show;
        if let Some(show) = show.filter(|_| goes_there) {
            (view.selection, view.shows_caret, view.is_jump) = (show, true, true);
        }
        // Whoever opens a file or goes to a line wants to work there, unless they are busy with something else.
        let is_free = match &self.view.focus {
            None => is_new || goes_there || is_left,
            Some(focus) => {
                let writes_there =
                    || matches!(find::node(desktop, focus), Some(UiNode::Input { .. }));
                focus.window == id.window && goes_there && !writes_there()
            }
        };
        if is_free && self.question.is_none() && desktop.focused.as_deref() == Some(&id.window) {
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
    found: &mut Vec<(WidgetKey, SheetPlace, Option<Selection>, &'n Seen)>,
) {
    if let UiNode::Document { id, path, sheet, show, seen: Some(seen), .. } = node {
        found.push((WidgetKey::new(window, id), (path.clone(), sheet.clone()), *show, seen));
    }
    node.children().into_iter().for_each(|child| add_documents(child, window, found));
}

fn is_same(a: &Seen, b: &Seen) -> bool {
    (a.first, a.total) == (b.first, b.total) && a.lines == b.lines
}

fn without_colors(seen: &Seen) -> Seen {
    Seen {
        lines: seen.lines.clone(),
        colors: Vec::new(),
        kinds: Vec::new(),
        numbers: Vec::new(),
        results: Vec::new(),
        changes: Vec::new(),
        pictures: Vec::new(),
        problem: String::new(),
        table: seen.table.clone(),
        word: None,
        ..*seen
    }
}
