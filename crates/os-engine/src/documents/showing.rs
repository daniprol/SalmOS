//! What a widget shows of a document, and what its app hears.

use os_core::{Actor, Message, Seen, UiNode, tr};
use serde_json::{Value, json};

use super::{DOCUMENT, Document, Look, plain};
use crate::runtime::{Origin, Runtime};

/// A document that is not longer than this is in the widget as a whole, so that most of them never have to
/// ask for more.
pub(super) const WHOLE: usize = 1000;
/// Two people who look at parts that are further away from each other than this can't both have theirs.
const MOST_APART: usize = 6000;

impl Runtime {
    /// Puts the visible lines into the widgets of a window.
    pub(crate) fn fill_documents(&self, window_id: &str, view: &mut UiNode) {
        let is_trial = self.is_trial(window_id);
        view.each(&mut |node| {
            let UiNode::Document { id, path, seen, .. } = node else { return };
            let whole_path = plain(&self.whole_path(window_id, path));
            let document = self.documents.loaded.get(&whole_path);
            let document = document.filter(|_| self.documents.may_use(window_id, &whole_path));
            *seen = Some(Box::new(match document {
                Some(document) => self.seen(window_id, id, document),
                None if path.is_empty() => Seen::default(),
                None if is_trial => problem(tr("Documents don't open while you try an app")),
                None => problem(tr("This document is not open")),
            }));
        });
    }

    fn seen(&self, window_id: &str, widget: &str, document: &Document) -> Seen {
        let total = document.lines().len();
        let looks = self.documents.looks.iter();
        let looks = looks.filter(|(it, _)| it.window == window_id && it.widget == widget);
        let (first, end) = if total <= WHOLE {
            (0, total)
        } else {
            range_of(looks.map(|(_, look)| look), total)
        };
        Seen {
            first,
            lines: document.lines()[first..end].to_vec(),
            colors: document.colors(first..end),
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
        let human = Actor::Human.to_string();
        let mut looks = self.documents.looks.iter();
        let look = looks.find(|(place, look)| {
            place.window == window_id && place.who == human && look.path == path
        });
        if let Some((_, look)) = look {
            about["selection"] = json!(look.selection);
        }
        about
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
