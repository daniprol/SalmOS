//! Looks at a file before and after the work of an agent.

use os_core::document::lines_of;
use os_core::{ChangeKind, Command, Line, Step};

use super::doubting::{Doubt, doubt_in_file};
use super::lines::{LineDifference, line_differences};
use super::{About, FileMark, Marking};
use crate::documents::tracing::turned;
use crate::effects::Request;
use crate::runtime::Runtime;

/// The files with the oldest marks lose them first.
const MOST_FILES: usize = 60;
const MOST_IN_FILE: usize = 2000;

/// An agent works in a file.
pub struct OpenFile {
    pub run: String,
    /// The window whose app writes it, or empty.
    window: String,
    /// `None` when it made the file. Then all of it is new, and marks would say nothing.
    before: Option<Vec<Line>>,
}

impl Runtime {
    /// Something changed a file, and `run` is the agent's that did it.
    pub(crate) fn file_work_goes_on(
        &mut self,
        run: Option<&str>,
        request: &Request,
        kind: &ChangeKind,
    ) {
        let typed = matches!(request.command, Command::EditDocument { seen: Some(_), .. });
        let window =
            if request.ticket.is_none() { request.window_id.clone() } else { String::new() };
        let (path, before) = match kind {
            ChangeKind::Edited { path, steps, .. } => (path, self.lines_before(path, steps)),
            ChangeKind::FileWritten { path, before, .. } => (path, before.as_deref().map(lines_of)),
            _ => return,
        };
        let path = &crate::documents::plain(path);
        if typed && let Some(marks) = self.marking.in_files.get_mut(path) {
            marks.retain(|it| !it.about.is_quiet());
        }
        let open = self.marking.open_files.get(path).map(|it| it.run.as_str());
        if open == run {
            return;
        }
        if open.is_some() {
            self.mark_file_work(path, before.clone());
        }
        if let Some(run) = run {
            self.look_at_readers(run);
            let work = OpenFile { run: run.into(), window, before };
            self.marking.open_files.insert(path.clone(), work);
        }
    }

    fn lines_before(&self, path: &str, steps: &[Step]) -> Option<Vec<Line>> {
        let mut lines = self.lines_now(path)?;
        for step in turned(steps) {
            step.apply(&mut lines).ok()?;
        }
        Some(lines)
    }

    /// The work in a file is over. `after` is the file at that moment, or as it is now.
    pub(super) fn mark_file_work(&mut self, path: &str, after: Option<Vec<Line>>) {
        let Some(work) = self.marking.open_files.remove(path) else { return };
        let Some(before) = work.before else { return };
        let Some(after) = after.or_else(|| self.lines_now(path)) else { return };
        let mut found = line_differences(path, &before, &after);
        found.truncate(MOST_IN_FILE);
        if found.is_empty() {
            return;
        }
        let marking = &mut self.marking;
        let mut marks = marking.in_files.remove(path).unwrap_or_default();
        marks.retain(|it| it.about.run == work.run || !it.about.is_quiet());
        for difference in found {
            let mut add = |difference: LineDifference, doubt: Option<String>| {
                let about = About { doubt, ..marking.about(&work.run) };
                marks.push(FileMark { window: work.window.clone(), about, difference });
            };
            match doubt_in_file(&difference, &before, &after) {
                Some(Doubt { words, column: Some(at) }) => {
                    add(difference.clone(), None);
                    add(LineDifference { part: Some((at, at + 1)), ..difference }, Some(words));
                }
                doubt => add(difference, doubt.map(|it| it.words)),
            }
        }
        marking.in_files.insert(path.into(), marks);
        while marking.in_files.len() > MOST_FILES {
            let oldest = |marks: &Vec<FileMark>| marks.last().map(|it| it.about.id);
            let first = marking.in_files.iter().min_by_key(|(_, marks)| oldest(marks));
            let Some(path) = first.map(|(path, _)| path.clone()) else { break };
            marking.in_files.remove(&path);
        }
        self.version += 1;
    }

    /// Lines come and go above a mark.
    pub(crate) fn move_marks(&mut self, path: &str, steps: &[Step]) {
        let Some(marks) = self.marking.in_files.get_mut(path) else { return };
        for mark in marks {
            for Step::Lines { at, old, new } in steps {
                let place = &mut mark.difference.at;
                if *place >= at + old.len() {
                    *place = *place - old.len() + new.len();
                } else if *place > *at {
                    *place = (*place).min(at + new.len());
                }
            }
        }
    }

    /// No window shows the file any more, and the person has seen what was new. What they should look at stays.
    pub(crate) fn forget_seen_file(&mut self, path: &str) {
        let Marking { in_files, .. } = &mut self.marking;
        if let Some(marks) = in_files.get_mut(path) {
            marks.retain(|it| !it.about.is_quiet());
        }
    }
}
