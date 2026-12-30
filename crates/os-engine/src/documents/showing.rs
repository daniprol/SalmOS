//! What a widget shows of a document, and what its app hears.

use std::ops::Range;

use os_core::document::TableShape;
use os_core::document::lists::numbers_of;
use os_core::document::sheets::{is_book, sheet_named};
use os_core::{Actor, DocumentLook, Message, Seen, UiNode, tr};
use serde_json::{Value, json};

use super::calculating::is_table;
use super::commenting::mark_comments;
use super::comparing::changes_seen;
use super::finding::mark_found;
use super::table::{Table, mark_cells};
use super::{DOCUMENT, Document, Look, plain};
use crate::runtime::{Cause, Runtime};

/// A document that is not longer than this is in the widget as a whole, so that most of them never have to
/// ask for more.
pub(super) const WHOLE: usize = 1000;
/// Two people who look at parts that are further away from each other than this can't both have theirs.
const MOST_APART: usize = 6000;

/// Which lines of a document a widget gets.
struct Part {
    /// The lines that the widget counts in: the rows of one sheet, or the whole document.
    rows: Range<usize>,
    /// The lines that it gets, counted from the start of `rows`.
    first: usize,
    end: usize,
    /// How the table looks, when the widget shows one.
    table: Option<TableShape>,
}

impl Runtime {
    /// Puts the visible lines into the widgets of a window.
    pub(crate) fn fill_documents(&self, window_id: &str, view: &mut UiNode) {
        view.each(&mut |node| {
            let Some(filled) = self.seen_in_widget(window_id, node) else { return };
            if let UiNode::Document { seen, .. } = node {
                *seen = Some(Box::new(filled));
            }
        });
    }

    /// What a document widget gets: its lines and what is marked in them, or why it has none. `None` for
    /// other widgets.
    fn seen_in_widget(&self, window_id: &str, node: &UiNode) -> Option<Seen> {
        let UiNode::Document { id, path, look, sheet, find, against, spelling, seen, .. } = node
        else {
            return None;
        };
        // It is open on the computer of the host, which has sent its lines.
        if seen.is_some() && self.is_visit(window_id) {
            return None;
        }
        let opened = |path: &str| {
            let path = plain(&self.whole_path(window_id, path));
            self.documents.opened_by(window_id, &path).ok()
        };
        let Some(document) = opened(path) else {
            if path.is_empty() {
                return Some(Seen::default());
            }
            if self.is_trial(window_id) {
                return Some(problem(tr("Documents don't open while you try an app")));
            }
            return Some(problem(tr("This document is not open")));
        };
        let part = self.part_shown(window_id, id, sheet, *look, document);
        let mut seen = seen_of(document, *look, part);
        if *look == DocumentLook::Table {
            mark_cells(&mut seen, find);
            return Some(seen);
        }
        if let Some(language) = spelling {
            self.mark_wrong(&mut seen, window_id, id, *language);
        }
        if seen.is_rich {
            mark_comments(&mut seen);
        }
        mark_found(&mut seen, find);
        if let Some(other) = opened(against).filter(|it| it.problem.is_empty()) {
            seen.changes = changes_seen(other.lines(), document.lines(), &seen);
        }
        Some(seen)
    }

    /// Which lines a widget gets, from what the people who look at it need.
    fn part_shown(
        &self,
        window_id: &str,
        widget: &str,
        sheet: &str,
        look: DocumentLook,
        document: &Document,
    ) -> Part {
        // One sheet of a book is like a document of its own. Without the sheet's name, it is the first one.
        let mut sheet_place = None;
        if look == DocumentLook::Table {
            let named = sheet_named(document.lines(), Some(sheet));
            sheet_place = named.or_else(|| sheet_named(document.lines(), None));
        }
        let rows = match &sheet_place {
            Some(place) => place.rows.clone(),
            None => 0..document.lines().len(),
        };
        let (mut first, end) = self.lines_shown(window_id, widget, sheet, rows.len());
        let mut table = None;
        if let Some(place) = &sheet_place {
            // A table begins with a whole row, which can have more than one line.
            let (line, row) = Table::of(document.lines(), place).start_of_row(first);
            first = line;
            table = Some(document.table_shape(place, row));
        }
        Part { rows, first, end, table }
    }

    /// The lines out of `total` that a widget needs.
    pub(super) fn lines_shown(
        &self,
        window_id: &str,
        widget: &str,
        sheet: &str,
        total: usize,
    ) -> (usize, usize) {
        if total <= WHOLE {
            return (0, total);
        }
        let looks = self.documents.looks.iter();
        let looks = looks.filter(|(it, look)| {
            it.window == window_id && it.widget == widget && look.sheet == sheet
        });
        range_of(looks.map(|(_, look)| look), total)
    }

    /// Tells every window that has a document open that something about it is new.
    pub(super) fn announce_document(&mut self, path: &str) {
        self.version += 1;
        for window_id in self.documents.windows_of(path) {
            self.tell_about_document(&window_id, path);
        }
    }

    pub(super) fn tell_about_document(&mut self, window_id: &str, path: &str) {
        let window = self.windows.get(window_id);
        if window.is_some_and(|window| window.wants(DOCUMENT)) {
            let mut payload = self.about_document(window_id, path);
            self.without_folder(window_id, &mut payload);
            let message = Message::new(Actor::System, window_id, DOCUMENT, payload);
            self.enqueue(message, Cause::PartOf(None));
        }
    }

    pub(super) fn about_document(&self, window_id: &str, path: &str) -> Value {
        let Some(document) = self.documents.loaded.get(path) else { return Value::Null };
        let mut about = json!({
            "path": path,
            "lines": document.lines().len(),
            "version": document.version,
            "saved": document.is_saved(),
        });
        if !document.problem.is_empty() {
            about["problem"] = json!(document.problem);
        }
        if let Some(original) = &document.original {
            if let Some(reason) = &original.read_only {
                about["read_only"] = json!(reason);
            }
            if let Some((_, reason)) = &original.refused {
                about["refused"] = json!(reason);
            }
        }
        let mut look = self.documents.look_at_path(window_id, path, &Actor::Human).cloned();
        if is_book(document.lines()) {
            let sheet = self.sheet_shown(window_id, path).unwrap_or_default();
            // Nobody has looked at another sheet that the app has just begun to show.
            if look.as_ref().is_none_or(|look| look.sheet != sheet) {
                look = Some(Look { sheet, ..Look::default() });
            }
        }
        let sheet = look.as_ref().map_or("", |look| &*look.sheet);
        if let Some(look) = &look {
            about["selection"] = json!(look.selection);
        }
        let selection = look.as_ref().map(|look| look.selection).unwrap_or_default();
        if let Some(style) = document.style_here(selection) {
            about["style"] = json!(style);
        }
        if let Some(comment) = document.comment_at(selection.to) {
            about["comment"] = json!(comment);
        }
        if let Some(cells) = document.cells_on_page(selection) {
            about["cells"] = json!(cells);
        }
        if is_table(path) {
            for more in [document.about_sheets(sheet), document.about_selected(sheet, selection)] {
                if let (Value::Object(about), Value::Object(more)) = (&mut about, more) {
                    about.extend(more);
                }
            }
        }
        about
    }

    /// The sheet that a window shows as a table. A CSV file has only one, without a name.
    pub(super) fn sheet_shown(&self, window_id: &str, path: &str) -> Option<String> {
        fn find(node: &UiNode, is_it: &dyn Fn(&str) -> bool) -> Option<String> {
            match node {
                UiNode::Document { path, sheet, look: DocumentLook::Table, .. } if is_it(path) => {
                    Some(sheet.clone())
                }
                _ => node.children().into_iter().find_map(|child| find(child, is_it)),
            }
        }
        let view = self.app(window_id)?.view();
        find(&view, &|shown| plain(&self.whole_path(window_id, shown)) == path)
    }
}

/// The lines of a part of a document, and what a widget shows with them.
fn seen_of(document: &Document, look: DocumentLook, part: Part) -> Seen {
    let Part { rows, first, end, table } = part;
    let lines = &document.lines()[rows.clone()];
    // The lines that the widget gets, counted from the start of the document.
    let whole = rows.start + first..rows.start + end;
    let results =
        if look == DocumentLook::Table { document.results(whole.clone()) } else { Vec::new() };
    let page = if look == DocumentLook::Page { document.page(whole.clone()) } else { None };
    let (kinds, colors) = match page {
        Some(page) => page,
        None => (Vec::new(), document.colors(whole)),
    };
    let is_rich = look == DocumentLook::Page && document.is_rich();
    // Numbered lists count from their first line, which can be above the screen.
    let mut numbers = if is_rich { numbers_of(&lines[..end]) } else { Vec::new() };
    numbers.drain(..first.min(numbers.len()));
    let pictures = match &document.original {
        Some(original) if is_rich => original.pictures_in(&lines[first..end]),
        _ => Vec::new(),
    };
    Seen {
        first,
        is_rich,
        numbers,
        pictures,
        table,
        kinds,
        changes: Vec::new(),
        word: None,
        lines: lines[first..end].to_vec(),
        colors,
        results,
        total: lines.len(),
        version: document.version,
        problem: document.problem.clone(),
    }
}

/// The lines that everybody needs, or those of the last one when that would be too many.
fn range_of<'l>(looks: impl Iterator<Item = &'l Look>, total: usize) -> (usize, usize) {
    let mut ranges = looks.map(|look| {
        let end = look.first.saturating_add(look.count).min(total);
        (look.first.min(end), end)
    });
    let Some(one) = ranges.next() else { return (0, WHOLE.min(total)) };
    let all = ranges.fold(one, |all, it| {
        let both = (all.0.min(it.0), all.1.max(it.1));
        if both.1 - both.0 <= MOST_APART { both } else { all }
    });
    (all.0, all.1)
}

fn problem(text: &str) -> Seen {
    Seen { problem: text.into(), ..Seen::default() }
}
