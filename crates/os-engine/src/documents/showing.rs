//! What a widget shows of a document, and what its app hears.

use os_core::{Actor, DocumentLook, Message, Seen, UiNode, tr};
use serde_json::{Value, json};

use super::calculating::is_table;
use super::comparing::changes_seen;
use super::finding::mark_found;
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

impl Runtime {
    /// Puts the visible lines into the widgets of a window.
    pub(crate) fn fill_documents(&self, window_id: &str, view: &mut UiNode) {
        let is_trial = self.is_trial(window_id);
        view.each(&mut |node| {
            let UiNode::Document { id, path, look, find, against, seen, .. } = node else {
                return;
            };
            let opened = |path: &str| {
                let path = plain(&self.whole_path(window_id, path));
                self.documents.opened_by(window_id, &path).ok()
            };
            let document = opened(path);
            *seen = Some(Box::new(match document {
                Some(document) => {
                    let mut seen = self.seen(window_id, id, *look, document);
                    if *look != DocumentLook::Table {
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

    fn seen(&self, window_id: &str, widget: &str, look: DocumentLook, document: &Document) -> Seen {
        let total = document.lines().len();
        let looks = self.documents.looks.iter();
        let looks = looks.filter(|(it, _)| it.window == window_id && it.widget == widget);
        let (first, end) =
            if total <= WHOLE { (0, total) } else { range_of(looks.map(|(_, look)| look), total) };
        let row = (look == DocumentLook::Table).then(|| document.start_of_row(first));
        let table = row.map(|(_, row)| document.table_shape(row));
        let first = row.map_or(first, |(line, _)| line);
        let results = if table.is_some() { document.results(first..end) } else { Vec::new() };
        let page = if look == DocumentLook::Page { document.page(first..end) } else { None };
        let (kinds, colors) = page.unwrap_or_else(|| (Vec::new(), document.colors(first..end)));
        Seen {
            first,
            table,
            kinds,
            changes: Vec::new(),
            lines: document.lines()[first..end].to_vec(),
            colors,
            results,
            total,
            version: document.version,
            problem: document.problem.clone(),
        }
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
        if let Some((_, look)) = &look {
            about["selection"] = json!(look.selection);
        }
        let selection = look.map(|(_, look)| look.selection).unwrap_or_default();
        if let Some(style) = document.style_here(selection) {
            about["style"] = json!(style);
        }
        if is_table(path)
            && let Value::Object(selected) = document.about_selected(selection)
        {
            about.as_object_mut().into_iter().for_each(|it| it.extend(selected.clone()));
        }
        about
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
                let selected = document.selected(selection, look).unwrap_or_default();
                if is_table {
                    fields.insert(
                        "cells".into(),
                        document.about_selected(selection)["cells"].clone(),
                    );
                    fields.insert("results".into(), document.results_by_name(MOST_RESULTS));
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
