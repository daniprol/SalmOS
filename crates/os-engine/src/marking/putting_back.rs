//! Puts back a single thing that an agent did, while the rest stays. It is a change by the person, so Undo takes it back
//! as one step.
//!
//! There are three ways, and none of them needs help from an app:
//!
//! - What is in a field is typed again, in the name of the person.
//! - In a file, only those lines or words change. An app that keeps its things in a file reads it again.
//! - In the model of any other app, one thing goes back to what it was. [`super::reversing`] finds out which one.

use os_core::document::cells::with_cell;
use os_core::document::put;
use os_core::{
    Actor, AppState, ChangeKind, Line, MarkKind, Message, OsError, Selection, Spot, Step, UiNode,
    tr,
};
use serde_json::json;

use super::lines::LineDifference;
use super::placing::place_in_lines;
use super::reversing::reversed;
use super::things::Thing;
use super::{FileMark, WindowMark, id_in};
use crate::desktop::{check_view, missing};
use crate::history::{Author, file_label, took_back_label};
use crate::runtime::{Cause, Runtime};

impl Runtime {
    /// Whether [`Runtime::put_back`] would work.
    pub(super) fn can_put_back(&self, window: &str, id: u64) -> bool {
        if self.file_mark(id).is_some() {
            return true;
        }
        let Some((_, mark)) = self.window_mark(window, id) else { return false };
        field_of(mark).is_some()
            || self.file_mark_for(mark).is_some()
            || mark.change.is_some() && !self.is_kept_in_file(window)
    }

    /// `os.put_back`
    pub(crate) fn put_back(&mut self, message: &Message, by: &Author) -> Result<(), OsError> {
        let id = id_in(message).ok_or_else(|| missing("id"))?;
        let window = &message.window_id;
        if let Some((path, _)) = self.file_mark(id) {
            return self.put_back_in_file(window, &path.clone(), id, by);
        }
        let Some((keeper, mark)) = self.window_mark(window, id) else { return Err(gone()) };
        if let Some(field) = field_of(mark).map(str::to_string) {
            return self.type_back(&keeper, &field, id, &message.actor);
        }
        if let Some((path, id)) = self.file_mark_for(mark) {
            return self.put_back_in_file(&keeper, &path, id, by);
        }
        let change = mark.change.clone().filter(|_| !self.is_kept_in_file(&keeper));
        let app = self.app(&keeper).ok_or_else(gone)?;
        let before = app.snapshot();
        let model = change.and_then(|it| reversed(&it, &before.model)).ok_or_else(gone)?;
        let after = AppState { model, ..before.clone() };
        let label = took_back_label(app.title());
        let runs_agent_code = self.runs_agent_code(&keeper);
        let app = self.app_mut(&keeper)?;
        app.restore(&after)?;
        if let Err(error) = check_view(&app.view(), &keeper, &app.capabilities(), runs_agent_code) {
            app.restore(&before)?;
            return Err(error);
        }
        let seq = self.last_seq();
        self.record(seq, by, &keeper, label, ChangeKind::App { before, after })?;
        self.forget_ideas(&keeper);
        self.version += 1;
        Ok(())
    }

    fn file_mark(&self, id: u64) -> Option<(&String, &FileMark)> {
        let mut all = self.marking.in_files.iter();
        all.find_map(|(path, marks)| Some((path, marks.iter().find(|it| it.about.id == id)?)))
    }

    /// A mark in a window, in the main one of a second view, or in a part.
    fn window_mark(&self, window: &str, id: u64) -> Option<(String, &WindowMark)> {
        let main = self.main_of(window).unwrap_or_else(|| window.into());
        let is_near = |it: &str| {
            it == main || it.strip_prefix(window).is_some_and(|rest| rest.starts_with('/'))
        };
        let mut all = self.marking.in_windows.iter().filter(|(it, _)| is_near(it));
        all.find_map(|(it, marks)| {
            Some((it.clone(), marks.iter().find(|mark| mark.about.id == id)?))
        })
    }

    /// The app wrote a file while the agent worked in it, so its model follows that file.
    fn is_kept_in_file(&self, window: &str) -> bool {
        self.marking.in_files.values().flatten().any(|it| it.window == window)
    }

    /// The same thing in a file that the run changed.
    pub(super) fn file_mark_for(&self, mark: &WindowMark) -> Option<(String, u64)> {
        let text = |it: &LineDifference| match it.kind {
            MarkKind::Gone { .. } if it.part.is_none() => os_core::document::text_of(&it.old),
            _ => os_core::document::text_of(&it.new),
        };
        let wanted: Vec<&str> = match &mark.difference.kind {
            MarkKind::Gone { old } if mark.difference.part.is_none() => old.lines().collect(),
            _ => mark.difference.thing.cells.iter().map(|cell| cell.trim()).collect(),
        };
        let is_it = |it: &&FileMark| {
            let text = text(&it.difference);
            let same_kind = std::mem::discriminant(&it.difference.kind)
                == std::mem::discriminant(&mark.difference.kind);
            it.about.run == mark.about.run
                && same_kind
                && wanted.iter().all(|words| text.contains(words))
        };
        let mut files = self.marking.in_files.iter();
        files.find_map(|(path, marks)| Some((path.clone(), marks.iter().find(is_it)?.about.id)))
    }

    fn put_back_in_file(
        &mut self,
        window: &str,
        path: &str,
        id: u64,
        by: &Author,
    ) -> Result<(), OsError> {
        let lines = self.lines_now(path).ok_or_else(gone)?;
        let mark = self.marking.in_files.get(path);
        let mark = mark.and_then(|marks| marks.iter().find(|it| it.about.id == id));
        let step = mark.and_then(|it| step_back(&it.difference, &lines)).ok_or_else(gone)?;
        let steps = self.edit_document(path, &Actor::System, &[step], None)?;
        self.save_documents();
        self.drop_unused_documents();
        let kind = ChangeKind::Edited { path: path.into(), steps, file: self.file_number(path) };
        let label = took_back_label(&file_label(&kind));
        self.touch(&kind);
        self.record(self.last_seq(), by, window, label, kind)?;
        self.announce_changed_files();
        Ok(())
    }

    /// The app hears the same as when the person types it.
    fn type_back(
        &mut self,
        window: &str,
        field: &str,
        id: u64,
        actor: &Actor,
    ) -> Result<(), OsError> {
        let view = self.app(window).ok_or_else(gone)?.view();
        let Some(UiNode::Input { value, .. } | UiNode::DateInput { value, .. }) = view.find(field)
        else {
            return Err(gone());
        };
        let (_, mark) = self.window_mark(window, id).ok_or_else(gone)?;
        let value = typed_back(mark, value).ok_or_else(gone)?;
        let (msg_type, payload) = match field.split_once(':') {
            Some((msg_type, arg)) => (msg_type, json!({ "value": value, "arg": arg })),
            None => (field, json!({ "value": value })),
        };
        let message = Message::new(actor.clone(), window, msg_type, payload);
        // The person goes on with this one mark, and not with the text.
        let kept = self.marking.in_windows.remove(window);
        let result = self.handle(message, Cause::Action(None));
        self.marking.in_windows.extend(kept.map(|marks| (window.into(), marks)));
        result
    }
}

fn gone() -> OsError {
    OsError::Invalid(tr("this can't be put back alone. Undo takes back all of it").into())
}

/// The id of the field that a mark is in.
fn field_of(mark: &WindowMark) -> Option<&str> {
    mark.difference.thing.widget.strip_prefix("input:")
}

/// The text of a field with one thing as it was.
fn typed_back(mark: &WindowMark, now: &str) -> Option<String> {
    let it = &mark.difference;
    let Thing { row, cells, .. } = &it.thing;
    let old = match &it.kind {
        MarkKind::Changed { old } | MarkKind::Gone { old } => old.clone(),
        _ => String::new(),
    };
    if row.is_none() && it.part.is_none() && it.count > 0 {
        // All of a field with one line.
        return (cells.first()? == now).then_some(old);
    }
    let mut lines: Vec<Line> = now.split('\n').map(Line::from).collect();
    let is_gone = it.count == 0;
    let wanted = LineDifference {
        kind: it.kind.clone(),
        at: row.unwrap_or(0) + usize::from(is_gone && it.is_after),
        new: if is_gone { Vec::new() } else { vec![Line::from(cells.first()?.as_str())] },
        old: if it.part.is_none() && !old.is_empty() {
            old.split('\n').map(Line::from).collect()
        } else {
            Vec::new()
        },
        part: it.part,
        cells: None,
        around: [None, None],
    };
    step_back(&wanted, &lines)?.apply(&mut lines).ok()?;
    let texts: Vec<&str> = lines.iter().map(|line| line.text.as_str()).collect();
    Some(texts.join("\n"))
}

/// The step that makes only this one difference go away.
fn step_back(it: &LineDifference, lines: &[Line]) -> Option<Step> {
    let (at, count, part) = place_in_lines(it, lines)?;
    let there = lines.get(at..at + count)?.to_vec();
    let Some((from, to)) = part else {
        return Some(Step::Lines { at, old: there, new: it.old.clone() });
    };
    let line = there.first()?;
    let old = match &it.kind {
        MarkKind::Changed { old } | MarkKind::Gone { old } => old.as_str(),
        _ => "",
    };
    if let Some(sign) = it.cells {
        let new = Line { text: with_cell(&line.text, sign, from, old), ..line.clone() };
        return Some(Step::Lines { at, old: vec![line.clone()], new: vec![new] });
    }
    let letter = |at: usize| line.text.chars().nth(at);
    let is_space = |at: Option<usize>| at.and_then(letter).is_none_or(char::is_whitespace);
    // Words come and go with a space of their own.
    let (mut from, mut words) = (from, old.to_string());
    if words.is_empty() && from > 0 && is_space(Some(from - 1)) {
        from -= 1;
    } else if from == to {
        if from > 0 && !is_space(Some(from - 1)) {
            words.insert(0, ' ');
        }
        if letter(to).is_some_and(char::is_alphanumeric) {
            words.push(' ');
        }
    }
    let spot = |letter| Spot { line: at, letter };
    put(lines, 0, Selection { from: spot(from), to: spot(to) }, &words).map(|(step, _)| step)
}
