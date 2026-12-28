//! Finding words in an open document, and putting others in their place.

use os_core::document::sheets::is_book;
use os_core::document::{Style, Words};
use os_core::{Command, Mark, MarkLook, OsError, Seen, Selection, TakeBack, tr_with};
use serde_json::json;

use super::comparing::{places_of_changes, steps_back};
use super::table::{places_in, replace_in};
use super::{Document, plain};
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
        if let (Wanted::Words(words), Some(sheet)) = (&what, self.sheet_shown(window_id, path)) {
            return document.find_in_cells(path, words, (&sheet, from), back);
        }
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
        let run = request.run().map(String::from);
        if let Command::EditDocument { path, style: Some(_), .. } = &request.command {
            let path = plain(path);
            return self.with_style(request, &path);
        }
        if let Command::EditDocument { comment: Some(_), .. } = &request.command {
            return self.with_comment(request);
        }
        let Command::EditDocument { path, steps, replace, table, take_back, style, .. } =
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
        if !table.is_empty() && document.is_rich() {
            let selected =
                self.documents.selected_by(&request.window_id, &plain(path), &request.actor);
            let (step, after) = document.change_on_page(selected, &std::mem::take(table))?;
            *steps = step.into_iter().collect();
            // Nothing has another style, but the person goes on in the new cell.
            *style = Some(Style { at: Some(after), ..Style::default() });
        } else if !table.is_empty() {
            *steps = document.steps_for("", &std::mem::take(table))?;
            self.check_rows(run.as_deref(), &plain(path), steps)?;
        }
        let Some(replace) = replace.take() else { return Ok(()) };
        *steps = match self.sheet_shown(&request.window_id, &plain(path)) {
            Some(sheet) => replace_in(document.lines(), &sheet, &replace)?,
            None if is_book(document.lines()) => replace_in(document.lines(), "", &replace)?,
            None => replace.steps(document.lines()),
        };
        if steps.is_empty() {
            let words: [(&str, &dyn std::fmt::Display); 2] =
                [("words", &replace.words), ("path", path)];
            return Err(OsError::File(tr_with("“{words}” is not in {path}", &words)));
        }
        Ok(())
    }
}

impl Document {
    /// The answer for a widget that shows cells.
    fn find_in_cells(
        &self,
        path: &str,
        words: &str,
        from: (&str, Selection),
        back: bool,
    ) -> Result<Outcome, OsError> {
        let results = &self.calculated.results;
        let places = places_in(self.lines(), results, &Words::new(words), from, back)?;
        let mut payload = json!({ "path": path, "words": words, "total": places.total });
        if let Some((index, sheet, spot)) = places.next {
            payload["index"] = json!(index);
            payload["selection"] = json!(Selection::caret(spot));
            if !sheet.is_empty() {
                payload["sheet"] = json!(sheet);
            }
        }
        Ok(Outcome { msg_type: "document_found", payload, ..Outcome::default() })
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
