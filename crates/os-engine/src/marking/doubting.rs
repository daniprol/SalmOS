//! Which marks the person should look at. Plain code finds the mistakes that a model doesn't see in its own work, such as
//! a price that is gone. Whoever writes for an agent can add a [`Remark`] about anything in a window or a file.

use os_core::document::cells::cells_of;
use os_core::document::text_of;
use os_core::{Line, LineKind, MarkKind, Message, OsError, Remark, Unsure, doubts};
use serde::Deserialize;

use super::comparing::Difference;
use super::lines::{LineDifference, separator_for};
use super::things::Thing;
use super::windows::Moment;
use super::{About, FileMark, Said, WindowMark};
use crate::history::Author;
use crate::runtime::Runtime;

/// Rows of the same table, to find another account than before.
const MOST_ROWS: usize = 20_000;

/// Why the person should look at it, and at which column when it is a whole row.
#[derive(Debug, PartialEq)]
pub struct Doubt {
    pub words: String,
    pub column: Option<usize>,
}

pub fn doubt_in_window(it: &Difference, moments: &(Moment, Moment)) -> Option<Doubt> {
    let texts = |things: &[Thing]| things.iter().map(Thing::text).collect::<Vec<_>>().join("\n");
    let all = || texts(&moments.1.things);
    match &it.kind {
        MarkKind::Gone { old } => about_all(doubts::lost(old, &all())),
        MarkKind::Changed { old } => about_all(lost(old, &shown(it), all)),
        MarkKind::New if it.thing.cells.len() > 1 && it.part.is_none() => {
            let is_beside = |thing: &&Thing| thing.widget == it.thing.widget;
            let rows = moments.0.things.iter().filter(is_beside).take(MOST_ROWS);
            other_account(
                &rows.map(|thing| thing.cells.clone()).collect::<Vec<_>>(),
                &it.thing.cells,
            )
        }
        _ => None,
    }
}

/// In a private app, such as Mail, an address in a line says who gets something.
pub fn new_address(it: &Difference, before: &Moment) -> Option<Doubt> {
    if !it.thing.is_field || matches!(it.kind, MarkKind::Gone { .. }) {
        return None;
    }
    let fields = before.things.iter().filter(|thing| thing.widget.starts_with("input:"));
    let known = fields.map(Thing::text).collect::<Vec<_>>().join("\n");
    about_all(doubts::new_address(&known, &it.thing.text()))
}

pub fn doubt_in_file(it: &LineDifference, before: &[Line], after: &[Line]) -> Option<Doubt> {
    let all = || text_of(after);
    match &it.kind {
        MarkKind::Gone { old } => about_all(doubts::lost(old, &all())),
        MarkKind::Changed { old } => about_all(lost(old, &written(it)?, all)),
        MarkKind::New if it.part.is_none() && it.new.len() == 1 => {
            let separator = it.cells?;
            let cells = |line: &Line| cells_of(&line.text, separator);
            let rows = before.iter().filter(|line| line.kind != LineKind::Sheet).take(MOST_ROWS);
            other_account(&rows.map(cells).collect::<Vec<_>>(), &cells(it.new.first()?))
        }
        _ => None,
    }
}

fn about_all(words: Option<String>) -> Option<Doubt> {
    words.map(|words| Doubt { words, column: None })
}

fn other_account(before: &[Vec<String>], row: &[String]) -> Option<Doubt> {
    let (column, words) = doubts::other_account(before, row)?;
    Some(Doubt { words, column: Some(column) })
}

/// Another amount in the place of an amount is what was asked for. No amount at all is not.
fn lost(old: &str, new: &str, all: impl Fn() -> String) -> Option<String> {
    doubts::lost(old, new)?;
    if new.contains(|letter: char| letter.is_ascii_digit()) {
        return None;
    }
    doubts::lost(old, &all())
}

/// What a difference has now.
fn shown(it: &Difference) -> String {
    match it.part {
        Some((from, _)) if it.thing.cells.len() > 1 => it.thing.cells[from].clone(),
        Some((from, to)) => it.thing.text().chars().skip(from).take(to - from).collect(),
        None => it.thing.text(),
    }
}

/// What stands in the changed place of a line.
fn written(it: &LineDifference) -> Option<String> {
    let text = &it.new.first()?.text;
    match (it.part, it.cells) {
        (Some((from, _)), Some(sign)) => cells_of(text, sign).into_iter().nth(from),
        (Some((from, to)), None) => Some(text.chars().skip(from).take(to - from).collect()),
        (None, _) => Some(text.clone()),
    }
}

impl Runtime {
    /// `os.remark`
    pub(crate) fn take_remark(&mut self, message: &Message, by: &Author) -> Result<(), OsError> {
        let remark = Remark::deserialize(&message.payload)?;
        let Some(run) = &by.run else {
            return Err(OsError::Denied("only an agent that works on a request says this".into()));
        };
        let has_nothing = remark.words.trim().is_empty() && remark.source.is_none();
        if remark.value.trim().is_empty() || has_nothing {
            return Err(OsError::Invalid("a remark needs `value` and `words`".into()));
        }
        self.windows.find_mut(&message.window_id)?;
        self.remark(run, &message.window_id, remark);
        Ok(())
    }

    /// Somebody who writes for the agent of a run says something about a place in a window, or in what the run changed.
    /// The place is found when the run ends.
    pub(crate) fn remark(&mut self, run: &str, window: &str, remark: Remark) {
        self.marking.remarks.push(Said { run: run.into(), window: window.into(), remark });
    }

    /// What the agent of a run said that it isn't sure about.
    pub(super) fn take_unsure(&mut self, run: &str) {
        let (mut window, mut unsure) = (String::new(), Vec::new());
        self.change_run(run, |it| (window, unsure) = (it.window_id.clone(), it.unsure.clone()));
        for Unsure { text, beside, why, .. } in unsure {
            let (value, words) = (text, why);
            let remark = Remark { value, beside, words, is_doubt: true, source: None };
            self.remark(run, &window, remark);
        }
    }

    /// First where the run changed something, and else anywhere in the window. Of what isn't there, nobody hears.
    pub(super) fn use_remarks(&mut self, run: &str) {
        let all = std::mem::take(&mut self.marking.remarks);
        let (mine, others): (Vec<_>, Vec<_>) = all.into_iter().partition(|it| it.run == run);
        self.marking.remarks = others;
        for Said { window, remark, .. } in mine {
            let files: Vec<String> = self.marking.in_files.keys().cloned().collect();
            let in_files = files.iter().any(|path| self.say_in_file(run, path, &remark, true));
            let windows: Vec<String> = self.marking.in_windows.keys().cloned().collect();
            let in_windows = windows.iter().any(|it| self.say_in_window(run, it, &remark, true));
            if !in_files && !in_windows && !self.say_in_window(run, &window, &remark, false) {
                let shown = self.paths_shown(&window);
                shown.iter().any(|path| self.say_in_file(run, path, &remark, false));
            }
        }
    }

    fn say_in_file(&mut self, run: &str, path: &str, remark: &Remark, is_marked: bool) -> bool {
        let Some(lines) = self.lines_now(path) else { return false };
        let empty = Vec::new();
        let marks = self.marking.in_files.get(path).unwrap_or(&empty);
        let mine = marks.iter().enumerate().filter(|(_, it)| it.about.run == run);
        let mine: Vec<(usize, &FileMark)> = mine.collect();
        let is_in = |mark: &FileMark, at: usize| {
            (mark.difference.at..mark.difference.at + mark.difference.new.len()).contains(&at)
        };
        let place = lines.iter().enumerate().position(|(at, line)| {
            is_about(remark, &line.text)
                && (!is_marked || mine.iter().any(|(_, mark)| is_in(mark, at)))
        });
        let Some(at) = place else { return false };
        let (line, cells) = (lines[at].clone(), separator_for(path, &lines));
        let part = match cells {
            Some(sign) => cell_with(&cells_of(&line.text, sign), &remark.value),
            None => letters_of(&line.text, &remark.value),
        };
        let there = mine.iter().filter(|(_, mark)| is_in(mark, at));
        let same = there.clone().find(|(_, it)| touch(it.difference.part, part)).map(|it| it.0);
        let is_new = there.clone().any(|(_, it)| it.difference.kind == MarkKind::New);
        let mut about = self.marking.about(run);
        let marks = self.marking.in_files.entry(path.into()).or_default();
        if let Some(index) = same.filter(|_| fits_in_mark(remark)) {
            add(&mut marks[index].about, remark);
            return true;
        }
        add(&mut about, remark);
        let kind = kind_for(remark, is_new);
        let difference = LineDifference {
            kind,
            at,
            new: vec![line],
            old: Vec::new(),
            part,
            cells,
            around: [None, None],
        };
        // The same place can be unclear again, and one note about it is enough.
        let is_old = |it: &FileMark| {
            matches!(it.difference.kind, MarkKind::Note { .. })
                && (&it.difference.new, it.difference.part) == (&difference.new, part)
        };
        marks.retain(|it| !is_old(it));
        marks.push(FileMark { window: String::new(), about, difference });
        true
    }

    fn say_in_window(&mut self, run: &str, id: &str, remark: &Remark, is_marked: bool) -> bool {
        let Some(moment) = self.moment(id) else { return false };
        let empty = Vec::new();
        let marks = self.marking.in_windows.get(id).unwrap_or(&empty);
        let mine = marks.iter().enumerate().filter(|(_, it)| it.about.run == run);
        let mine: Vec<(usize, &WindowMark)> = mine.collect();
        let thing = moment.things.iter().find(|thing| {
            is_about(remark, &thing.text())
                && (!is_marked || mine.iter().any(|(_, it)| it.difference.thing.is_like(thing)))
        });
        let Some(thing) = thing.cloned() else { return false };
        let part = match thing.cells.len() {
            1 => letters_of(&thing.cells[0], &remark.value),
            _ => cell_with(&thing.cells, &remark.value),
        };
        let there = mine.iter().filter(|(_, it)| it.difference.thing.is_like(&thing));
        let same = there.clone().find(|(_, it)| touch(it.difference.part, part)).map(|it| it.0);
        let is_new = there.clone().any(|(_, it)| it.difference.kind == MarkKind::New);
        let mut about = self.marking.about(run);
        let marks = self.marking.in_windows.entry(id.into()).or_default();
        if let Some(index) = same.filter(|_| fits_in_mark(remark)) {
            add(&mut marks[index].about, remark);
            return true;
        }
        add(&mut about, remark);
        let kind = kind_for(remark, is_new);
        let difference = Difference { kind, thing, is_after: false, count: 1, up: 0, part };
        let mark = WindowMark { about, difference, left: 0, change: None };
        marks.push(mark);
        true
    }
}

fn is_about(remark: &Remark, text: &str) -> bool {
    !remark.value.trim().is_empty()
        && text.contains(remark.value.trim())
        && remark.beside.iter().all(|it| text.contains(it.trim()))
}

fn letters_of(text: &str, value: &str) -> Option<(usize, usize)> {
    let from = text[..text.find(value.trim())?].chars().count();
    Some((from, from + value.trim().chars().count()))
}

fn cell_with(cells: &[String], value: &str) -> Option<(usize, usize)> {
    let is_it = |cell: &String| cell.trim() == value.trim();
    let at = cells.iter().position(is_it);
    let at = at.or_else(|| cells.iter().position(|cell| cell.contains(value.trim())))?;
    Some((at, at + 1))
}

/// Whether two parts of a line have something in common. A mark on all of a line is another one.
fn touch(mark: Option<(usize, usize)>, part: Option<(usize, usize)>) -> bool {
    match (mark, part) {
        (Some(mark), Some(part)) => mark.0 < part.1 && part.0 < mark.1,
        (mark, part) => mark == part,
    }
}

/// A note has a mark of its own, because a mark says only one thing.
fn fits_in_mark(remark: &Remark) -> bool {
    remark.is_doubt || remark.words.is_empty()
}

fn kind_for(remark: &Remark, is_new: bool) -> MarkKind {
    match is_new && fits_in_mark(remark) {
        true => MarkKind::New,
        false if remark.is_doubt => MarkKind::Note { words: String::new() },
        false => MarkKind::Note { words: remark.words.clone() },
    }
}

fn add(about: &mut About, remark: &Remark) {
    if remark.is_doubt && !remark.words.is_empty() {
        about.doubt = Some(remark.words.clone());
    }
    if remark.source.is_some() {
        about.source.clone_from(&remark.source);
    }
}
