//! What people and agents write beside the words of a Word file. Each change is a step for the line that has the comment, so
//! undo, saving and the question before it work as for a key.

use std::collections::BTreeSet;
use std::ops::Range;

use os_core::document::cells::{CELL, PARAGRAPH};
use os_core::document::{CommentChange, Note, Words, word_at};
use os_core::{
    Actor, Command, Comment, Line, Mark, MarkLook, OsError, Seen, Selection, Spot, Step, tr,
    tr_with,
};
use serde_json::{Value, json};

use super::{Document, plain};
use crate::effects::Request;
use crate::lua::local_times;
use crate::runtime::Runtime;

/// New comments count from here. Word counts from 0, so they never have the number of one that nobody sees.
const FIRST_NEW: u32 = 1_000_000;

impl Runtime {
    /// Makes the step of a command that is about a comment, before the gate.
    pub(super) fn with_comment(&self, request: &mut Request) -> Result<(), OsError> {
        let note = self.note_by(request);
        let Command::EditDocument { path, steps, comment, .. } = &mut request.command else {
            return Ok(());
        };
        let Some(change) = comment else { return Ok(()) };
        let (window, path) = (&request.window_id, plain(path));
        let document = self.documents.opened_by(window, &path)?;
        let selected = self.documents.selected_by(window, &path, &request.actor);
        *steps = vec![document.change_comments(&path, change, selected, note)?];
        Ok(())
    }

    /// The note that a request writes. Nobody says themselves who they are.
    fn note_by(&self, request: &Request) -> Note {
        let who = match &request.actor {
            Actor::Human | Actor::Device(_) => self.person_name(),
            Actor::Remote(name) => name.clone(),
            Actor::Agent(_) => tr("Agent").into(),
            Actor::System => self.title_of(&request.window_id),
        };
        let times = local_times(&[(self.clock)()]).unwrap_or_default();
        // The form of Word, which means the clock on the wall by it.
        let when = times.first().map_or(String::new(), |time| time.replace(' ', "T") + ":00Z");
        Note { who, when, ..Note::default() }
    }
}

impl Document {
    /// The step for a change of the comments. `note` says who wrote it and when.
    pub(super) fn change_comments(
        &self,
        path: &str,
        change: &CommentChange,
        selected: Selection,
        note: Note,
    ) -> Result<Step, OsError> {
        self.can_change()?;
        if !self.is_rich() {
            return Err(OsError::File(tr("only a Word file can have comments").into()));
        }
        let written = |text: &str| {
            let text = text.trim().replace("\r\n", "\n");
            let text: String = text.chars().filter(|it| *it == '\n' || !it.is_control()).collect();
            if text.is_empty() {
                return Err(OsError::Invalid(tr("a comment needs some words").into()));
            }
            Ok(Note { id: self.next_note(), text, ..note.clone() })
        };
        let (at, line) = match change {
            CommentChange::Add { text, words, at } => {
                let (at, place) = match words {
                    Some(words) => self.place_with(words, path)?,
                    None => self.place_in(at.unwrap_or(selected)),
                };
                let mut line = self.lines()[at].clone();
                let notes = vec![written(text)?];
                let Range { start: from, end: to } = place;
                line.comments.push(Comment { from, to, is_done: false, notes });
                (at, line)
            }
            CommentChange::Answer { id, text } => {
                let (at, comment, _) = self.comment_with(*id)?;
                let note = written(text)?;
                self.with_comment(at, |all| all[comment].notes.push(note))
            }
            CommentChange::Resolve { id, done } => {
                let (at, comment, _) = self.comment_with(*id)?;
                self.with_comment(at, |all| all[comment].is_done = *done)
            }
            CommentChange::Remove { id } => {
                let (at, comment, note) = self.comment_with(*id)?;
                self.with_comment(at, |all| {
                    if note == 0 {
                        all.remove(comment);
                    } else {
                        all[comment].notes.remove(note);
                    }
                })
            }
        };
        Ok(Step::Lines { at, old: vec![self.lines()[at].clone()], new: vec![line] })
    }

    fn with_comment(&self, at: usize, change: impl FnOnce(&mut Vec<Comment>)) -> (usize, Line) {
        let mut line = self.lines()[at].clone();
        change(&mut line.comments);
        (at, line)
    }

    /// Every comment with the line that it is in.
    fn comments(&self) -> impl Iterator<Item = (usize, usize, &Comment)> {
        let lines = self.lines().iter().enumerate();
        lines.flat_map(|(at, line)| {
            line.comments.iter().enumerate().map(move |(index, it)| (at, index, it))
        })
    }

    /// Takes copies of comments out of what a step brings. Whoever pastes words a second time means only the words.
    pub(super) fn without_copies(&self, mut step: Step) -> Step {
        let Step::Lines { old, new, .. } = &mut step;
        if new.iter().all(|line| line.comments.is_empty()) {
            return step;
        }
        let there: BTreeSet<u32> = self.comments().map(|(.., it)| it.id()).collect();
        let replaced: BTreeSet<u32> =
            old.iter().flat_map(|line| &line.comments).map(Comment::id).collect();
        let mut known: BTreeSet<u32> = &there - &replaced;
        for line in new {
            line.comments.retain(|it| known.insert(it.id()));
        }
        step
    }

    fn next_note(&self) -> u32 {
        let ids = self.comments().flat_map(|(.., it)| it.notes.iter().map(|note| note.id));
        ids.max().unwrap_or(0).max(FIRST_NEW - 1).saturating_add(1)
    }

    /// Where a note is: its line, and the places of its comment and of the note among the others.
    fn comment_with(&self, id: u32) -> Result<(usize, usize, usize), OsError> {
        let mut all = self.comments().filter_map(|(at, index, it)| {
            Some((at, index, it.notes.iter().position(|note| note.id == id)?))
        });
        let gone = || OsError::Invalid(tr("this comment is not there any more").into());
        all.next().ok_or_else(gone)
    }

    fn place_with(&self, words: &str, path: &str) -> Result<(usize, Range<usize>), OsError> {
        let wanted = Words::new(words);
        let mut lines = self.lines().iter().enumerate();
        let found =
            lines.find_map(|(at, line)| Some((at, wanted.in_line(&line.text).into_iter().next()?)));
        found.ok_or_else(|| {
            OsError::Invalid(tr_with(
                "“{words}” is not in {path}",
                &[("words", &words), ("path", &path)],
            ))
        })
    }

    /// The words that a comment is about when these are selected: those in the last line, and in the last cell of a row.
    /// Without a selection it is the word at the caret, or only its place.
    fn place_in(&self, selected: Selection) -> (usize, Range<usize>) {
        let (from, mut to) = selected.ends();
        // Whoever selects a whole line has the caret in the next one.
        if to.letter == 0 && from.line < to.line {
            to = Spot { line: to.line - 1, letter: usize::MAX };
        }
        let at = to.line.min(self.lines().len() - 1);
        let line = &self.lines()[at];
        let end = to.letter.min(line.letters());
        if from == to {
            return (at, word_at(&line.text, end).unwrap_or(end..end));
        }
        let start = if from.line == at { from.letter.min(end) } else { 0 };
        let letters = line.text.chars().take(end).skip(start);
        let sign = letters.collect::<Vec<_>>();
        let sign = sign.iter().rposition(|letter| matches!(*letter, CELL | PARAGRAPH));
        (at, sign.map_or(start, |sign| start + sign + 1)..end)
    }

    /// `{ id, line, selection, words, done, notes: [{ id, who, when, text }] }` for each one.
    pub(super) fn list_comments(&self, most: usize) -> Vec<Value> {
        let list = self.comments().take(most).map(|(at, _, it)| {
            let words = self.lines()[at].split_at(it.to).0.split_at(it.from).1;
            let spot = |letter| Spot { line: at, letter };
            let when = |note: &Note| {
                let time: String = note.when.chars().take(16).collect();
                time.replace('T', " ")
            };
            let notes = it.notes.iter().map(|note| {
                json!({ "id": note.id, "who": note.who, "when": when(note), "text": note.text })
            });
            json!({
                "id": it.id(),
                "line": at,
                "selection": Selection { from: spot(it.from), to: spot(it.to) },
                "words": words.in_words(),
                "done": it.is_done,
                "notes": notes.collect::<Vec<_>>(),
            })
        });
        list.collect()
    }

    /// The comment around the caret: the one with the fewest words.
    pub(super) fn comment_at(&self, caret: Spot) -> Option<u32> {
        let line = self.lines().get(caret.line)?;
        let here = line.comments.iter().filter(|it| (it.from..=it.to).contains(&caret.letter));
        here.min_by_key(|it| (it.to - it.from, it.is_done)).map(Comment::id)
    }
}

/// Which comment a change was about, and where it is now. Its place is gone with it.
pub(super) fn commented(
    change: &CommentChange,
    steps: &[Step],
) -> Option<(u32, Option<Selection>)> {
    let in_lines = |lines: &[Line], from: usize| -> Vec<(usize, Comment)> {
        let lines = lines.iter().enumerate();
        lines
            .flat_map(|(at, it)| it.comments.iter().map(move |it| (from + at, it.clone())))
            .collect()
    };
    let Step::Lines { at, old, new } = steps.first()?;
    let (old, new) = (in_lines(old, *at), in_lines(new, *at));
    let (line, it) = match change {
        CommentChange::Add { .. } => {
            new.into_iter().find(|(_, it)| old.iter().all(|(_, other)| other.id() != it.id()))?
        }
        CommentChange::Answer { id, .. }
        | CommentChange::Resolve { id, .. }
        | CommentChange::Remove { id } => {
            let is_it = |it: &Comment| it.notes.iter().any(|note| note.id == *id);
            let was = old.into_iter().find(|(_, it)| is_it(it))?.1.id();
            match new.into_iter().find(|(_, it)| it.id() == was) {
                Some(now) => now,
                None => return Some((was, None)),
            }
        }
    };
    let spot = |letter| Spot { line, letter };
    Some((it.id(), Some(Selection { from: spot(it.from), to: spot(it.to) })))
}

/// The comments of a file for whoever reads it as a text, behind its last line. Nothing when it has none.
pub(super) fn in_text(lines: &[Line]) -> String {
    let mut text = String::new();
    for (at, line) in lines.iter().enumerate() {
        for it in &line.comments {
            let words = line.split_at(it.to).0.split_at(it.from).1.in_words();
            let done = if it.is_done { ", done" } else { "" };
            text += &format!(
                "\n[comment {}, line {}{done}, on “{words}”] {}",
                it.id(),
                at + 1,
                it.in_words()
            );
        }
    }
    if text.is_empty() {
        return text;
    }
    format!(
        "\n\n[Comments, which are no part of the text. Its app answers and resolves them]{text}"
    )
}

/// Marks the words with comments in the lines that a widget gets.
pub(super) fn mark_comments(seen: &mut Seen) {
    if seen.lines.iter().all(|line| line.comments.is_empty()) {
        return;
    }
    seen.colors.resize(seen.lines.len(), Vec::new());
    for (line, marks) in seen.lines.iter().zip(&mut seen.colors) {
        let open = line.comments.iter().filter(|it| !it.is_done);
        marks.extend(open.map(|it| {
            // One about a place shows at the letter before it.
            let from = if it.from == it.to { it.from.saturating_sub(1) } else { it.from };
            Mark { from, to: it.to.max(from + 1), look: MarkLook::Commented }
        }));
    }
}
