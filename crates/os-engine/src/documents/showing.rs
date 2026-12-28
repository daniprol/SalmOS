//! What a widget shows of a document, and what its app hears.

use os_core::document::lists::numbers_of;
use os_core::document::sheets::{is_book, sheet_named};
use os_core::{Actor, DocumentLook, Message, Seen, UiNode, tr};
use serde_json::{Value, json};

use super::calculating::is_table;
use super::comparing::changes_seen;
use super::finding::mark_found;
use super::table::{Table, mark_cells};
use super::{DOCUMENT, Document, Look, Place, plain};
use crate::runtime::{Origin, Runtime};

/// A document that is not longer than this is in the widget as a whole, so that most of them never have to
/// ask for more.
pub(super) const WHOLE: usize = 1000;
/// Two people who look at parts that are further away from each other than this can't both have theirs.
const MOST_APART: usize = 6000;
/// How much of what is selected an agent sees, in letters.
const MOST_SELECTED: usize = 2000;

/// How many results of formulas an agent sees.
const MOST_RESULTS: usize = 60;
/// And how many words that are spelled wrong.
const MOST_WRONG: usize = 60;

impl Runtime {
    /// Puts the visible lines into the widgets of a window.
    pub(crate) fn fill_documents(&self, window_id: &str, view: &mut UiNode) {
        let is_trial = self.is_trial(window_id);
        view.each(&mut |node| {
            let UiNode::Document { id, path, look, sheet, find, against, spelling, seen, .. } =
                node
            else {
                return;
            };
            let opened = |path: &str| {
                let path = plain(&self.whole_path(window_id, path));
                self.documents.opened_by(window_id, &path).ok()
            };
            let document = opened(path);
            *seen = Some(Box::new(match document {
                Some(document) => {
                    let mut seen = self.seen(window_id, (id, sheet), *look, document);
                    if *look == DocumentLook::Table {
                        mark_cells(&mut seen, find);
                    } else {
                        if let Some(language) = spelling {
                            self.mark_wrong(&mut seen, (window_id, id), *language);
                        }
                        mark_found(&mut seen, find);
                        if let Some(other) = opened(against).filter(|it| it.problem.is_empty()) {
                            seen.changes = changes_seen(other.lines(), document.lines(), &seen);
                        }
                    }
                    seen
                }
                None if path.is_empty() => Seen::default(),
                None if is_trial => problem(tr("Documents don't open while you try an app")),
                None => problem(tr("This document is not open")),
            }));
        });
    }

    fn seen(
        &self,
        window_id: &str,
        (widget, sheet): (&str, &str),
        look: DocumentLook,
        document: &Document,
    ) -> Seen {
        // One sheet of a book is like a document of its own.
        let is_table = look == DocumentLook::Table;
        let named = sheet_named(document.lines(), is_table.then_some(sheet));
        let place = named.or_else(|| sheet_named(document.lines(), None)).filter(|_| is_table);
        let part = place.as_ref().map_or(0..document.lines().len(), |place| place.rows.clone());
        let lines = &document.lines()[part.clone()];
        let total = lines.len();
        let (first, end) = self.lines_shown((window_id, widget, sheet), total);
        let row = place.map(|place| {
            let (line, row) = Table::of(document.lines(), &place).start_of_row(first);
            (line, document.table_shape(&place, row))
        });
        let (first, table) = row.map_or((first, None), |(line, table)| (line, Some(table)));
        let whole = part.start + first..part.start + end;
        let results = if is_table { document.results(whole.clone()) } else { Vec::new() };
        let page = if look == DocumentLook::Page { document.page(whole.clone()) } else { None };
        let (kinds, colors) = page.unwrap_or_else(|| (Vec::new(), document.colors(whole)));
        let is_rich = look == DocumentLook::Page && document.is_rich();
        let mut numbers = if is_rich { numbers_of(&lines[..end]) } else { Vec::new() };
        numbers.drain(..first.min(numbers.len()));
        Seen {
            first,
            is_rich,
            numbers,
            pictures: match &document.original {
                Some(original) if is_rich => original.pictures_in(&lines[first..end]),
                _ => Vec::new(),
            },
            table,
            kinds,
            changes: Vec::new(),
            word: None,
            lines: lines[first..end].to_vec(),
            colors,
            results,
            total,
            version: document.version,
            problem: document.problem.clone(),
        }
    }

    /// The lines out of `total` that a widget needs.
    pub(super) fn lines_shown(
        &self,
        (window_id, widget, sheet): (&str, &str, &str),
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
            self.enqueue(message, Origin::PartOf(None));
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
        let human = Actor::Human.to_string();
        let mut looks = self.documents.looks.iter();
        let look = looks.find(|(place, look)| {
            place.window == window_id && place.who == human && look.path == path
        });
        let mut look = look.map(|(_, look)| look.clone());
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

impl Runtime {
    /// Adds to the widgets of a window what an agent wants to know about its documents: how long they are,
    /// and where the person is. The text is a file, which it can read in parts.
    pub(crate) fn describe_documents(&self, window_id: &str, widgets: &mut Value) {
        match widgets {
            Value::Array(all) => {
                all.iter_mut().for_each(|widget| self.describe_documents(window_id, widget));
            }
            Value::Object(fields) if fields.get("type").is_some_and(|it| it == "document") => {
                let text =
                    |name: &str| fields.get(name).and_then(Value::as_str).unwrap_or_default();
                let path = plain(&self.whole_path(window_id, text("path")));
                let sheet = text("sheet").to_string();
                let human = Actor::Human.to_string();
                let is_here = |place: &Place| {
                    place.window == window_id && place.widget == text("id") && place.who == human
                };
                let look = self.documents.looks.iter().find(|(place, _)| is_here(place));
                let selection = look.map(|(_, look)| look.selection).unwrap_or_default();
                if !self.documents.may_use(window_id, &path) {
                    return;
                }
                let Some(document) = self.documents.loaded.get(&path) else { return };
                fields.insert("path".into(), json!(path));
                fields.insert("line_count".into(), json!(document.lines().len()));
                fields.insert("caret_line".into(), json!(selection.to.line + 1));
                let is_table = fields.get("look").is_some_and(|look| look == "table");
                let look = if is_table { DocumentLook::Table } else { DocumentLook::Code };
                let selected = document.selected(&sheet, selection, look).unwrap_or_default();
                if is_table {
                    fields.insert(
                        "cells".into(),
                        document.about_selected(&sheet, selection)["cells"].clone(),
                    );
                    fields.insert("results".into(), document.results_by_name(&sheet, MOST_RESULTS));
                }
                if let Some(cells) = document.cells_on_page(selection) {
                    fields.insert("cells".into(), json!(cells));
                }
                let language = fields.get("spelling").cloned();
                let language = language.and_then(|it| serde_json::from_value(it).ok());
                if let Some(language) = language {
                    let mut wrong = self.wrong_words(document, language);
                    wrong.truncate(MOST_WRONG);
                    fields.insert("spelled_wrong".into(), json!(wrong));
                }
                if !selected.is_empty() {
                    fields.insert(
                        "selected".into(),
                        crate::harness::cut(&selected, MOST_SELECTED).into(),
                    );
                }
            }
            Value::Object(fields) => {
                fields.values_mut().for_each(|field| self.describe_documents(window_id, field));
            }
            _ => {}
        }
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
