//! One open document. It knows its latest steps, so that somebody who saw an older version can still change it:
//! their step moves out of the way of what others did in the meantime.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::ops::Range;

use os_core::document::{lines_of, text_of};
use os_core::{Actor, Line, LineKind, Mark, OsError, Step, tr};

use super::calculating::Calculated;
use super::colors::Colors;
use super::original::Original;
use crate::effects::Stamp;

/// How many steps somebody can be behind. After that, their step still counts when the old lines are there.
const REMEMBERED: usize = 200;

pub struct Document {
    lines: Vec<Line>,
    /// Grows with every step.
    pub version: u64,
    /// The latest steps and who did them. The last one led to `version`.
    steps: VecDeque<(Actor, Step)>,
    /// The steps that are not in the file yet.
    unsaved: Vec<Step>,
    /// When the last of them was done.
    pub edited_ms: Option<u64>,
    /// The file as it was when it was read or saved.
    pub stamp: Option<Stamp>,
    /// Why it can't be shown or changed. Usually empty.
    pub problem: String,
    /// Its lines are on their way, see [`super::formats`]. Until then it is as it was.
    pub is_reading: bool,
    /// Only for a file that is no text.
    pub original: Option<Original>,
    colors: RefCell<Colors>,
    /// Only for tables.
    pub(super) calculated: Calculated,
}

impl Document {
    pub fn new(path: &str, text: &str, stamp: Option<Stamp>) -> Self {
        Document {
            lines: lines_of(text),
            version: 1,
            steps: VecDeque::new(),
            unsaved: Vec::new(),
            edited_ms: None,
            stamp,
            problem: String::new(),
            is_reading: false,
            original: None,
            colors: RefCell::new(Colors::for_file(path)),
            calculated: Calculated::default(),
        }
    }

    pub fn with_problem(path: &str, problem: String) -> Self {
        Document { problem, ..Document::new(path, "", None) }
    }

    pub fn lines(&self) -> &[Line] {
        &self.lines
    }

    pub fn text(&self) -> String {
        text_of(&self.lines)
    }

    pub fn is_saved(&self) -> bool {
        self.unsaved.is_empty() && self.original.as_ref().is_none_or(|it| !it.is_saving())
    }

    /// Starts with other lines, which nobody typed.
    pub(super) fn replace_lines(&mut self, lines: Vec<Line>) {
        self.lines = lines;
        self.colors.borrow_mut().forget_from(0);
        self.version += 1;
        // Nobody can have seen the lines as they are now.
        self.steps.clear();
    }

    pub(super) fn take_unsaved(&mut self) -> Vec<Step> {
        std::mem::take(&mut self.unsaved)
    }

    /// Steps from before those that are not in the file yet are not in it either.
    pub(super) fn are_unsaved(&mut self, steps: Vec<Step>) {
        self.unsaved.splice(..0, steps);
    }

    /// The colors of some lines. Nothing for a file that is no code.
    pub fn colors(&self, range: Range<usize>) -> Vec<Vec<Mark>> {
        self.colors.borrow_mut().of_lines(&self.lines, range)
    }

    /// The kinds of some lines on a page and the looks of their words, for a file that says it with signs.
    pub fn page(&self, range: Range<usize>) -> Option<(Vec<LineKind>, Vec<Vec<Mark>>)> {
        self.colors.borrow_mut().of_page(&self.lines, range)
    }

    /// Fails with the reason when nobody can change it.
    pub(super) fn can_change(&self) -> Result<(), OsError> {
        let read_only = self.original.as_ref().and_then(|it| it.read_only.clone());
        match read_only.or_else(|| Some(self.problem.clone()).filter(|it| !it.is_empty())) {
            Some(reason) => Err(OsError::File(reason)),
            None => Ok(()),
        }
    }

    /// Does some steps, one after the other. All of them happen, or none. `seen` is the version that
    /// `by` had on the screen, where they know that. Returns the steps as they were really done.
    pub fn edit(
        &mut self,
        by: &Actor,
        steps: &[Step],
        seen: Option<u64>,
    ) -> Result<Vec<Step>, OsError> {
        self.can_change()?;
        let mut others = self.since(seen.unwrap_or(self.version), by);
        let mut done: Vec<Step> = Vec::new();
        for step in steps {
            // The step moves past what others did, which its author had not seen.
            let step = others.iter().fold(step.clone(), |step, it| step.after(it).unwrap_or(step));
            match self.place_and_apply(step, seen.is_some()) {
                Ok(step) => {
                    others = others.iter().filter_map(|other| other.after(&step)).collect();
                    done.push(step);
                }
                Err(error) => {
                    self.roll_back(&done)?;
                    return Err(error);
                }
            }
        }
        for step in &done {
            self.note(by, step.clone());
        }
        Ok(done)
    }

    /// Finds where one step goes now, and changes the lines with it.
    fn place_and_apply(&mut self, step: Step, can_merge: bool) -> Result<Step, OsError> {
        let step = self.place(step, can_merge)?;
        step.apply(&mut self.lines)?;
        Ok(step)
    }

    /// Takes back the steps that were done, the last one first.
    fn roll_back(&mut self, done: &[Step]) -> Result<(), OsError> {
        for step in done.iter().rev() {
            step.turned().apply(&mut self.lines)?;
        }
        Ok(())
    }

    /// The remembered steps since a version, with who did them.
    fn done_since(&self, version: u64) -> impl Iterator<Item = &(Actor, Step)> {
        let missed = usize::try_from(self.version.saturating_sub(version)).unwrap_or(usize::MAX);
        let from = self.steps.len().saturating_sub(missed);
        self.steps.range(from..)
    }

    /// What others did since a version. Whoever typed two letters has seen the first one, although the
    /// screen doesn't show it yet.
    fn since(&self, version: u64, by: &Actor) -> Vec<Step> {
        let by_others = self.done_since(version).filter(|(who, _)| who != by);
        by_others.map(|(_, step)| step.clone()).collect()
    }

    /// What everybody did since a version.
    pub(super) fn steps_since(&self, version: u64) -> Vec<Step> {
        self.done_since(version).map(|(_, step)| step.clone()).collect()
    }

    /// Where a line was that is now at `start`, for `by`, who saw `version` and knows what they did themselves.
    pub(super) fn start_seen(&self, start: usize, version: u64, by: &Actor) -> usize {
        self.since(version, by).iter().rev().fold(start, |start, step| {
            let Step::Lines { at, old, new } = step;
            let is_above = *at < start && at + new.len() <= start;
            if is_above { start - new.len() + old.len() } else { start }
        })
    }

    /// The step where its old lines are now.
    fn place(&self, step: Step, can_merge: bool) -> Result<Step, OsError> {
        let step = match &self.original {
            Some(original) => self.without_copies(original.own(step).filled_in(&self.lines)),
            None => step,
        };
        if step.fits(&self.lines) {
            return Ok(step);
        }
        let Step::Lines { at, old, new } = &step;
        let merged = self.lines.get(*at).filter(|_| can_merge);
        if let Some(step) = merged.and_then(|now| step.merged_into(now)) {
            return Ok(step);
        }
        match self.find(old) {
            Some(at) => {
                let found = Step::Lines { at, old: old.clone(), new: new.clone() };
                Ok(found.filled_in(&self.lines))
            }
            None => Err(OsError::File(
                tr("somebody else has changed these lines. Look at them again").into(),
            )),
        }
    }

    /// Where these lines are, if there is only one such place.
    fn find(&self, wanted: &[Line]) -> Option<usize> {
        let first = wanted.first()?;
        if wanted.iter().all(|line| line.text.trim().is_empty()) {
            return None;
        }
        let starts = self.lines.iter().enumerate().filter(|(_, line)| first.can_mean(line));
        let are_there = |at: &usize| {
            let here = self.lines.get(*at..at + wanted.len());
            here.is_some_and(|here| wanted.iter().zip(here).all(|(it, line)| it.can_mean(line)))
        };
        let mut found = starts.map(|(at, _)| at).filter(are_there);
        let at = found.next()?;
        found.next().is_none().then_some(at)
    }

    /// Remembers a step that has just happened.
    fn note(&mut self, by: &Actor, step: Step) {
        let Step::Lines { at, .. } = &step;
        self.colors.borrow_mut().forget_from(*at);
        self.version += 1;
        self.move_results(&step);
        if !self.unsaved.last_mut().is_some_and(|last| last.join(&step)) {
            self.unsaved.push(step.clone());
        }
        self.steps.push_back((by.clone(), step));
        if self.steps.len() > REMEMBERED {
            self.steps.pop_front();
        }
    }

    pub fn saved(&mut self, stamp: Option<Stamp>) {
        (self.stamp, self.edited_ms) = (stamp, None);
        self.unsaved.clear();
    }

    /// Another program, or somebody in SalmOS, wrote this text to the file. What was typed since the last
    /// save stays. When both changed the same lines, the document stays as it is, and the answer is the step
    /// that leads from the other text to this one, so that undo can show the other one.
    pub fn renew(&mut self, text: &str, stamp: Option<Stamp>) -> Option<Step> {
        self.stamp = stamp;
        self.problem.clear();
        let theirs = lines_of(text);
        let mut base = self.lines.clone();
        for step in self.unsaved.iter().rev() {
            // It was just possible in the other direction.
            step.turned().apply(&mut base).ok()?;
        }
        let mut other = Step::between(&base, &theirs)?;
        let mut mine = Vec::new();
        for step in &self.unsaved {
            let (Some(moved), Some(later)) = (step.after(&other), other.after(step)) else {
                let kept = Step::between(&theirs, &self.lines)?;
                self.unsaved = vec![kept.clone()];
                return Some(kept);
            };
            mine.push(moved);
            other = later;
        }
        if other.apply(&mut self.lines).is_ok() {
            self.note(&Actor::System, other);
            self.unsaved = mine;
        }
        None
    }

    /// The file is gone, or it is no text any more.
    pub fn fail(&mut self, problem: String) {
        if self.problem != problem {
            self.version += 1;
        }
        (self.problem, self.stamp) = (problem, None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ANA: fn() -> Actor = || Actor::Remote("ana".into());

    fn step(at: usize, old: &[&str], new: &[&str]) -> Step {
        let lines = |texts: &[&str]| texts.iter().map(|text| Line::from(*text)).collect();
        Step::Lines { at, old: lines(old), new: lines(new) }
    }

    fn document(text: &str) -> Document {
        Document::new("a.txt", text, None)
    }

    #[test]
    fn whoever_saw_an_older_version_changes_the_same_line() {
        let mut it = document("a\nb\nc");
        it.edit(&Actor::Human, &[step(0, &[], &["new", "lines"])], None).unwrap();
        it.edit(&ANA(), &[step(2, &["c"], &["C"])], Some(1)).unwrap();
        assert_eq!(it.text(), "new\nlines\na\nb\nC");
    }

    #[test]
    fn two_people_type_in_one_line() {
        let mut it = document("milk");
        it.edit(&Actor::Human, &[step(0, &["milk"], &["oat milk"])], None).unwrap();
        it.edit(&ANA(), &[step(0, &["milk"], &["milk!"])], Some(1)).unwrap();
        assert_eq!(it.text(), "oat milk!");
        // Her second letter is on its way before she sees any of it.
        it.edit(&ANA(), &[step(0, &["milk!"], &["milk!!"])], Some(1)).unwrap();
        assert_eq!(it.text(), "oat milk!!");
    }

    #[test]
    fn all_steps_happen_or_none() {
        let mut it = document("a\nb\nc");
        let steps = [step(0, &["a"], &["A", "A"]), step(3, &["x"], &["y"])];
        assert!(it.edit(&Actor::Human, &steps, None).is_err());
        assert_eq!((it.text().as_str(), it.version), ("a\nb\nc", 1));
        let steps = [step(0, &["a"], &["A", "A"]), step(3, &["c"], &["C"])];
        it.edit(&Actor::Human, &steps, None).unwrap();
        assert_eq!(it.text(), "A\nA\nb\nC");
    }

    #[test]
    fn lines_that_moved_are_found_only_when_there_is_one_such_place() {
        let mut it = document("x\na\nb\n\n");
        it.edit(&Actor::Human, &[step(0, &["a", "b"], &["c"])], None).unwrap();
        assert_eq!(it.text(), "x\nc\n\n");
        let mut twice = document("x\na\na");
        assert!(twice.edit(&Actor::Human, &[step(0, &["a"], &["c"])], None).is_err());
        assert!(it.edit(&Actor::Human, &[step(0, &[""], &["c"])], None).is_err());
    }

    #[test]
    fn a_file_that_another_program_changed_keeps_what_was_typed() {
        let mut it = document("a\nb\nc");
        it.edit(&Actor::Human, &[step(2, &["c"], &["typed"])], None).unwrap();
        assert_eq!(it.renew("first\na\nb\nc", None), None);
        assert_eq!(it.text(), "first\na\nb\ntyped");
        assert!(!it.is_saved());

        // Both changed the same line.
        let kept = it.renew("first\na\nb\nother", None).unwrap();
        assert_eq!(it.text(), "first\na\nb\ntyped");
        assert_eq!(kept, step(3, &["other"], &["typed"]));
    }
}
