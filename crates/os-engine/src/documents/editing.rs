//! How documents change: by the person's keys, by commands, and by undo.

use os_core::{
    ChangeKind, Command, DocumentLook, Message, OsError, Selection, Step, TableChange, UiNode,
    document, tr, tr_with,
};
use serde::Deserialize;
use serde_json::json;

use super::as_text::readable;
use super::commenting::commented;
use super::finding::Wanted;
use super::pictures::brings_objects;
use super::showing::WHOLE;
use super::table::{check_large_cells, sheet_in};
use super::tracing::turned;
use super::{DOCUMENT, Document, Look, Place, plain};
use crate::effects::{Outcome, Request};
use crate::runtime::Runtime;

/// The most lines that a widget can ask for.
const MOST_LINES: usize = 5000;

/// The payload of `os.edit`: what somebody typed in a widget.
#[derive(Deserialize)]
struct Typed {
    id: String,
    /// The version that was on the screen.
    version: u64,
    steps: Vec<Step>,
    /// What is selected now, after the steps.
    selection: Option<Selection>,
    /// What only the OS can do, because it has all rows.
    #[serde(default)]
    table: Vec<TableChange>,
    /// Text in the place of a selection that goes beyond the lines on the screen.
    put: Option<Put>,
}

#[derive(Deserialize)]
struct Put {
    selection: Selection,
    text: String,
    /// How the widget shows the document, because a selection in a table is a block of cells.
    #[serde(default)]
    look: DocumentLook,
}

/// The payload of `os.copy_lines`.
#[derive(Deserialize)]
struct Copied {
    id: String,
    selection: Selection,
    #[serde(default)]
    look: DocumentLook,
}

/// The payload of `os.look`: where somebody is in a document.
#[derive(Deserialize)]
struct Looked {
    id: String,
    first: usize,
    count: usize,
    selection: Selection,
}

impl Runtime {
    /// `os.edit`. It becomes a command of the window, so the gate has the same rules for it as for an app that
    /// saves a file.
    pub(crate) fn type_in_document(&mut self, message: &Message) -> Result<(), OsError> {
        let Typed { id, version, mut steps, selection, put, table } =
            Typed::deserialize(&message.payload)?;
        let window_id = message.window_id.clone();
        let (path, sheet, look) = self.shown_in(&window_id, &id)?;
        let document = self.document_of(&window_id, &path)?;
        // The widget counts from the first row of its sheet.
        let start = match look {
            DocumentLook::Table => sheet_in(document.lines(), &sheet)?.rows.start,
            _ => 0,
        };
        let seen_start = document.start_seen(start, version, &message.actor);
        steps = steps.into_iter().map(|step| step.moved_by(seen_start)).collect();
        if let Some(put) = put {
            steps.extend(steps_for_put(document, &sheet, start, version, put)?);
        }
        let mut seen = version;
        if !table.is_empty() {
            // These steps are made from the lines as they are now.
            steps.extend(document.steps_for(&sheet, &table)?);
            seen = document.version;
        }
        if let Some(selection) = selection {
            let place =
                Place { window: window_id.clone(), widget: id, who: message.actor.to_string() };
            self.remember_selection(place, &path, sheet, selection);
        }
        self.submit_edit(message, path, steps, seen);
        Ok(())
    }

    /// Remembers what somebody selected while they typed.
    fn remember_selection(
        &mut self,
        place: Place,
        path: &str,
        sheet: String,
        selection: Selection,
    ) {
        let whole_path = plain(&self.whole_path(&place.window, path));
        let look = self.documents.looks.entry(place).or_insert_with(|| Look {
            path: whole_path,
            sheet: sheet.clone(),
            first: 0,
            count: WHOLE,
            selection,
            is_typing: true,
        });
        (look.selection, look.sheet, look.is_typing) = (selection, sheet, true);
    }

    /// Sends the steps that somebody typed through the gate, as a command of their window.
    pub(super) fn submit_edit(
        &mut self,
        message: &Message,
        path: String,
        steps: Vec<Step>,
        seen: u64,
    ) {
        let window_id = message.window_id.clone();
        let step = crate::history::Step {
            seq: self.last_seq(),
            actor: message.actor.clone(),
            label: tr_with("Edited {path}", &[("path", &path)]),
            why: None,
            run: None,
            from_timer: false,
        };
        let request = Request {
            actor: message.actor.clone(),
            code_was_patched: self.runs_agent_code(&window_id),
            command: Command::EditDocument {
                path,
                steps,
                replace: None,
                table: Vec::new(),
                take_back: None,
                style: None,
                comment: None,
                seen: Some(seen),
            },
            window_id,
            step: Some(step),
            ticket: None,
        };
        let app = self.app(&request.window_id);
        let capabilities = app.map(|app| app.capabilities()).unwrap_or_default();
        self.submit(request, &capabilities);
    }

    /// `os.look`: which lines somebody needs, and what they have selected. Nothing remembers it.
    pub(crate) fn look_at_document(&mut self, message: &Message) -> Result<(), OsError> {
        let Looked { id, first, count, selection } = Looked::deserialize(&message.payload)?;
        let window = message.window_id.clone();
        let (path, sheet, _) = self.shown_in(&window, &id)?;
        let path = plain(&self.whole_path(&window, &path));
        let place = Place { window, widget: id, who: message.actor.to_string() };
        let count = count.min(MOST_LINES);
        // The widget tells where it is after each letter too.
        let old = self.documents.looks.get(&place);
        let is_typing = old.is_some_and(|old| old.is_typing && old.selection == selection);
        let sheet_now = sheet.clone();
        let look =
            Look { path: path.clone(), sheet: sheet_now, first, count, selection, is_typing };
        let old = self.documents.looks.insert(place, look);
        self.version += 1;
        if old.is_none_or(|old| (old.selection, old.sheet) != (selection, sheet)) {
            self.tell_about_document(&message.window_id, &path);
        }
        Ok(())
    }

    /// `os.copy_lines`: puts lines on the clipboard that the screen doesn't have.
    pub(crate) fn copy_lines(&mut self, message: &Message) -> Result<(), OsError> {
        let Copied { id, selection, look } = Copied::deserialize(&message.payload)?;
        let (path, sheet, _) = self.shown_in(&message.window_id, &id)?;
        let document = self.document_of(&message.window_id, &path)?;
        self.to_copy = document.copied(&sheet, selection, look);
        Ok(())
    }

    /// The document behind a path that a window has open.
    pub(crate) fn document_of(&self, window_id: &str, path: &str) -> Result<&Document, OsError> {
        self.documents.opened_by(window_id, &plain(&self.whole_path(window_id, path)))
    }

    /// The document that a widget shows, as its app calls it, the sheet of a book, and how it shows it.
    pub(crate) fn shown_in(
        &self,
        window_id: &str,
        widget: &str,
    ) -> Result<(String, String, DocumentLook), OsError> {
        let view = self.app(window_id).map(|app| app.view());
        let Some(view) = view else { return Err(OsError::UnknownWindow(window_id.into())) };
        match view.find(widget) {
            Some(UiNode::Document { path, sheet, look, .. }) => {
                Ok((path.clone(), sheet.clone(), *look))
            }
            _ => Err(OsError::Invalid(format!("`{window_id}` has no document `{widget}`"))),
        }
    }

    /// Carries out the two commands about documents.
    pub(crate) fn use_document(&mut self, request: &Request) -> Result<Outcome, OsError> {
        match &request.command {
            Command::OpenDocument { path } => {
                let path = plain(path);
                self.open_for(&request.window_id, &path)?;
                let payload = self.about_document(&request.window_id, &path);
                Ok(Outcome { msg_type: DOCUMENT, payload, ..Outcome::default() })
            }
            Command::CloseDocument { path } => {
                self.close_for(&request.window_id, &plain(path));
                Ok(Outcome::default())
            }
            Command::EditDocument { path, steps, style, comment, seen, .. } => {
                let path = &plain(path);
                let is_open = self.documents.may_use(&request.window_id, path);
                if request.ticket.is_none() && !is_open {
                    let text = format!("open `{path}` with `open_document` first");
                    return Err(OsError::Denied(text));
                }
                let mut done = Outcome { payload: json!({ "path": path }), ..Outcome::default() };
                if let Some(after) = style.as_ref().and_then(|style| style.at) {
                    done.msg_type = "document_styled";
                    done.payload["selection"] = json!(after);
                    if steps.is_empty() {
                        return Ok(done);
                    }
                }
                let steps = self.edit_document(path, &request.acting_as(), steps, *seen)?;
                self.note_own_steps(request.run(), path, &steps);
                if let Some(after) = style.as_ref().and_then(|style| style.at) {
                    self.go_on_at(&request.window_id, path, after);
                }
                let about = comment.as_ref().and_then(|change| commented(change, &steps));
                if let Some((id, selection)) = about {
                    done.msg_type = "document_commented";
                    done.payload["id"] = json!(id);
                    done.payload["selection"] = json!(selection);
                }
                // Only what a person types is saved a moment later.
                let is_typed = seen.is_some();
                if !is_typed {
                    self.save_documents();
                    self.drop_unused_documents();
                }
                // Sorting what is sorted already is nothing to undo.
                let is_new = !steps.is_empty();
                let file = self.documents.loaded.get(path).and_then(Document::file);
                let change = is_new.then(|| ChangeKind::Edited { path: path.clone(), steps, file });
                Ok(Outcome { change, ..done })
            }
            Command::FindInDocument { path, words, against, from, back } => {
                let what = if against.is_empty() {
                    Wanted::Words(words)
                } else {
                    Wanted::ChangesFrom(against)
                };
                self.find_in_document(&request.window_id, &plain(path), what, *from, *back)
            }
            Command::ReadCells { path, at } => {
                let path = plain(path);
                let rows = self.documents.opened_by(&request.window_id, &path)?.values(at)?;
                let payload = json!({ "path": path, "at": at, "rows": rows });
                Ok(Outcome { msg_type: "cells_read", payload, ..Outcome::default() })
            }
            Command::OutlineDocument { path } => self.outline(&request.window_id, &plain(path)),
            _ => Err(OsError::Invalid("this command is not about a document".into())),
        }
    }

    /// The whole text of a document without and with some steps. `None` when they don't fit any more.
    pub(crate) fn texts_around(&self, path: &str, steps: &[Step]) -> Option<(String, String)> {
        let old = self.lines_now(&plain(path))?;
        let mut new = old.clone();
        for step in steps {
            step.clone().filled_in(&new).apply(&mut new).ok()?;
        }
        Some((readable(&old), readable(&new)))
    }

    /// The person goes on there. The app has heard of the change with what was selected before it.
    pub(super) fn go_on_at(&mut self, window_id: &str, path: &str, selection: Selection) {
        self.documents.select(window_id, path, selection);
        self.tell_about_document(window_id, path);
    }

    /// See [`ChangeKind::Edited`].
    pub(crate) fn file_number(&self, path: &str) -> Option<u64> {
        self.documents.loaded.get(path).and_then(Document::file)
    }

    pub(crate) fn edit_document(
        &mut self,
        path: &str,
        by: &os_core::Actor,
        steps: &[Step],
        seen: Option<u64>,
    ) -> Result<Vec<Step>, OsError> {
        self.load_document(path)?;
        let now = (self.clock)();
        let Some(document) = self.documents.loaded.get_mut(path) else { return Ok(Vec::new()) };
        let done = document.edit(by, steps, seen)?;
        document.edited_ms = Some(now);
        // Whoever looks at lines further down keeps them.
        for look in self.documents.looks.values_mut().filter(|look| look.path == path) {
            let sheet = sheet_in(document.lines(), &look.sheet);
            let start = sheet.map_or(0, |sheet| sheet.rows.start);
            for Step::Lines { at, old, new } in &done {
                if *at >= start && at + old.len() <= start + look.first {
                    look.first = look.first - old.len() + new.len();
                }
            }
        }
        self.move_marks(path, &done);
        self.announce_document(path);
        Ok(done)
    }

    /// Undo and redo of [`ChangeKind::Edited`]. Refuses when the lines have changed since, so that undo never
    /// destroys newer work.
    pub(crate) fn move_document(
        &mut self,
        path: &str,
        steps: &[Step],
        file: Option<u64>,
        back: bool,
    ) -> Result<(), OsError> {
        // What the person decided about a copy stays, and what they typed in it doesn't matter any more.
        if self.place_of(path).is_err() {
            return Ok(());
        }
        let steps: Vec<Step> = if back { turned(steps) } else { steps.to_vec() };
        self.load_document(path)?;
        let now = self.documents.loaded.get(path).and_then(Document::file);
        if now != file && steps.iter().any(brings_objects) {
            return Err(OsError::File(
                tr("a picture, note or table of an older version of this file can't come back")
                    .into(),
            ));
        }
        self.edit_document(path, &os_core::Actor::System, &steps, None)?;
        self.save_documents();
        self.drop_unused_documents();
        Ok(())
    }
}

/// The step that puts text in the place of a selection that goes beyond the lines on the screen. `start` is
/// the line where the widget begins to count, and `version` the one that it has shown.
fn steps_for_put(
    document: &Document,
    sheet: &str,
    start: usize,
    version: u64,
    put: Put,
) -> Result<Option<Step>, OsError> {
    let Put { selection, text, look } = put;
    // The screen has not seen these lines, so nobody can say where they are now.
    if document.version != version {
        let text = tr("somebody else has changed these lines. Look at them again");
        return Err(OsError::File(text.into()));
    }
    match look {
        DocumentLook::Table => {
            let rows = document.rows(sheet)?;
            let step = rows.put(selection, &text).map(|(step, _)| step);
            if let Some(step) = &step {
                check_large_cells(rows.lines, step)?;
            }
            Ok(step.map(|step| step.moved_by(start)))
        }
        _ => Ok(document::put(document.lines(), 0, selection, &text).map(|(step, _)| step)),
    }
}
