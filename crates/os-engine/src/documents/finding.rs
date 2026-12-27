//! Finding words in an open document, and putting others in their place.

use os_core::document::Words;
use os_core::{Command, Mark, MarkLook, OsError, Seen, Selection, TakeBack, tr_with};
use serde_json::json;

use super::comparing::{places_of_changes, steps_back};
use super::plain;
use crate::effects::{Outcome, Request};
use crate::runtime::Runtime;

/// What to look for.
pub(super) enum Wanted<'w> {
    Words(&'w str),
    /// Lines that are different from another document.
    ChangesFrom(&'w str),
}

impl Runtime {
    pub(super) fn find_in_document(
        &self,
        window_id: &str,
        path: &str,
        what: Wanted,
        from: Selection,
        back: bool,
    ) -> Result<Outcome, OsError> {
        let document = self.documents.opened_by(window_id, path)?;
        let (places, mut payload) = match what {
            Wanted::Words(words) => {
                let places = Words::new(words).places(document.lines(), from, back);
                (places, json!({ "path": path, "words": words }))
            }
            Wanted::ChangesFrom(against) => {
                let other = self.documents.opened_by(window_id, &plain(against))?;
                let places = places_of_changes(other.lines(), document.lines(), from, back);
                (places, json!({ "path": path, "against": against }))
            }
        };
        payload["total"] = json!(places.total);
        if let Some((index, selection)) = places.next {
            payload["index"] = json!(index);
            payload["selection"] = json!(selection);
        }
        Ok(Outcome { msg_type: "document_found", payload, ..Outcome::default() })
    }

    /// Makes the steps of a command that replaces words, changes a table or takes changes back. It happens before the
    /// gate, so that a question shows the lines, and nothing else is changed than what somebody agreed to.
    pub(crate) fn with_steps(&self, request: &mut Request) -> Result<(), OsError> {
        if let Command::EditDocument { path, style: Some(_), .. } = &request.command {
            let path = plain(path);
            return self.with_style(request, &path);
        }
        let Command::EditDocument { path, steps, replace, table, take_back, .. } =
            &mut request.command
        else {
            return Ok(());
        };
        if let Some(TakeBack { against, at }) = take_back.take() {
            let document = self.documents.opened_by(&request.window_id, &plain(path))?;
            let other = self.documents.opened_by(&request.window_id, &plain(&against))?;
            *steps = steps_back(other.lines(), document.lines(), at);
            return Ok(());
        }
        if replace.is_none() && table.is_empty() {
            return Ok(());
        }
        let document = self.documents.opened_by(&request.window_id, &plain(path))?;
        if !table.is_empty() {
            *steps = document.steps_for("", &std::mem::take(table))?;
        }
        let Some(replace) = replace.take() else { return Ok(()) };
        *steps = replace.steps(document.lines());
        if steps.is_empty() {
            let words: [(&str, &dyn std::fmt::Display); 2] =
                [("words", &replace.words), ("path", path)];
            return Err(OsError::File(tr_with("“{words}” is not in {path}", &words)));
        }
        Ok(())
    }
}

/// Marks the words in the lines that a widget gets.
pub(super) fn mark_found(seen: &mut Seen, words: &str) {
    if words.is_empty() {
        return;
    }
    let words = Words::new(words);
    seen.colors.resize(seen.lines.len(), Vec::new());
    for (line, marks) in seen.lines.iter().zip(&mut seen.colors) {
        let places = words.in_line(&line.text).into_iter();
        marks.extend(places.map(|it| Mark { from: it.start, to: it.end, look: MarkLook::Found }));
    }
}
