//! "Go on with the rest": the person did the first part of a job by hand, and a model does the others in the same way.
//!
//! It is a request like every other, with the same mode, questions, costs, steps and Undo. Only its first turn is
//! different: one quick question without tools ([`Quick::GoOn`]), which takes seconds and not half a minute. The
//! model gets what the person just did (`just_did`), what is in the window, and what is open beside it. It answers
//! with changes and never with code, and SalmOS checks each of them. When it can't, or when one doesn't fit, the
//! usual agent goes on with the same request.
//!
//! Filling the rest of a column is the same with another question, see [`cells`]. No app knows about this. A window
//! with a file gets new lines (`line_changes`), and every other one the messages that the person's own hands would
//! have sent.

mod cells;
mod state;

use os_core::{
    Actor, Changes, Fill, LineChange, OsError, Outcome, Quick, QuickAnswer, StepKind, ToolCall,
    Unsure, tr, tr_with,
};
use serde_json::Value;

use self::cells::Question;
use super::cut_line;
use super::line_changes::{Area, command_for};
use super::task::Wait;
use crate::builds::build_of;
use crate::documents::AskedRow;
use crate::jobs::JobResult;
use crate::people::answer_of;
use crate::permissions::paths::is_private;
use crate::reviews::review_of;
use crate::runtime::Runtime;

const MAX_DOUBT: usize = 80;

/// How a request goes on with the work of the person.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GoOn {
    /// All that is left to do in the window.
    Rest,
    /// Only what is selected.
    Selected,
    /// Some cells of a table, in a few columns.
    Cells(Fill),
}

impl Runtime {
    /// Asks the quick question. Returns false when only the usual agent can do it.
    pub(super) fn go_on(&mut self, id: &str) -> Result<bool, OsError> {
        let Some(task) = self.harness.task(id) else { return Ok(false) };
        let (window_id, how) = (task.prompt.window_id.clone(), task.prompt.goes_on.clone());
        let Some(how) = how.filter(|_| task.turns == 0 && task.history.is_empty()) else {
            return Ok(false);
        };
        let is_apart = build_of(&window_id).is_some()
            || answer_of(&window_id).is_some()
            || review_of(&window_id).is_some();
        if is_apart || self.is_closed_to_models(&window_id) || self.branch_of(Some(id)).is_some() {
            return Ok(false);
        }
        let (about, question) = match &how {
            GoOn::Cells(fill) => (Quick::Fill, self.state_to_fill(&window_id, fill)?),
            _ => {
                let question = self.state_to_go_on(&window_id, &how)?;
                (
                    Quick::GoOn,
                    question.map(|(state, shown)| Question { state, shown, asked: Vec::new() }),
                )
            }
        };
        let Some(Question { state, shown, asked }) = question else { return Ok(false) };
        let brain = self.harness.brain_of(id);
        let brain = brain.ok_or_else(|| OsError::Brain("the agent was disconnected".into()))?;
        let foreign = shown.iter().flat_map(|window| self.foreign_in(window)).collect();
        self.learn_from_others(id);
        self.learn(id, foreign);
        if let Some(task) = self.harness.task(id) {
            (task.turns, task.waiting_for) = (1, Wait::Brain);
        }
        let now = (self.clock)();
        self.change_run(id, |run| {
            run.outcome = Outcome::Working;
            run.started_ms.get_or_insert(now);
        });
        let doing = match about {
            Quick::Fill => tr("Looking at your examples"),
            _ => tr("Looking at what you did"),
        };
        self.begin_step(id, StepKind::Think, doing.into(), String::new());
        let task_id = id.to_string();
        self.jobs.spawn(
            move || brain.call(|brain| (brain.quick(about, &state), brain.take_usage())),
            move |answer| {
                let (answer, usage) =
                    answer.unwrap_or_else(|crash| (Err(OsError::Brain(crash)), Vec::new()));
                JobResult::WentOn { task_id, window_id, answer, asked, usage }
            },
        );
        Ok(true)
    }

    /// The file in which the person has selected something, first the one that they changed.
    fn file_selected_in(&self, window_id: &str) -> Option<String> {
        let main = self.main_of(window_id).unwrap_or_else(|| window_id.into());
        let opened = self.documents.opened_in(&main).map(String::from);
        let mut paths = self.file_changed_in(window_id).into_iter().chain(opened);
        paths
            .find(|path| !is_private(path) && self.documents.selected_in(window_id, path).is_some())
    }

    fn area_of(&self, window_id: &str, path: &str, how: &GoOn) -> Option<Area> {
        let selection = self.documents.selected_in(window_id, path)?;
        (*how == GoOn::Selected).then(|| Area::of(selection, path))
    }

    /// The answer to the quick question. When it is no use, the usual agent begins.
    pub(crate) fn take_quick_answer(
        &mut self,
        id: &str,
        answer: Result<QuickAnswer, OsError>,
        asked: &[AskedRow],
    ) {
        self.forget_single_grants(id);
        let Some(task) = self.harness.task(id) else { return };
        task.waiting_for = Wait::Nothing;
        let (window_id, how) = (task.prompt.window_id.clone(), task.prompt.goes_on.clone());
        self.end_thinking(id);
        let Some((answer, how)) = answer.ok().zip(how) else { return };
        let calls = match (&how, answer) {
            (GoOn::Cells(fill), QuickAnswer::Cells(cells)) if cells.cant.trim().is_empty() => {
                self.calls_to_fill(&window_id, fill, &cells, asked)
            }
            (_, QuickAnswer::Changes(changes)) => self.calls_to_change(&window_id, &how, &changes),
            _ => None,
        };
        let Some((calls, unsure)) = calls else { return };
        self.change_run(id, |run| run.unsure = unsure);
        if let Some(task) = self.harness.task(id) {
            task.calls = calls.into();
        }
    }

    /// The calls that make the changes and tell the person about them.
    fn calls_to_change(
        &self,
        window_id: &str,
        how: &GoOn,
        changes: &Changes,
    ) -> Option<(Vec<ToolCall>, Vec<Unsure>)> {
        if !changes.cant.trim().is_empty() || changes.is_empty() {
            return None;
        }
        let path = match how {
            GoOn::Rest => self.file_changed_in(window_id),
            GoOn::Selected => self.file_selected_in(window_id),
            GoOn::Cells(_) => return None,
        };
        let (mut calls, unsure) = self.calls_for(window_id, path, changes, how)?;
        let what = unsure.iter().find_map(|it| it.path.clone());
        let what = what.or_else(|| match calls.first() {
            Some(ToolCall::ChangeLines { path, .. }) => Some(path.clone()),
            _ => None,
        });
        let what = what.unwrap_or_else(|| self.title_of(window_id));
        let text = in_words(&what, changes, &unsure);
        calls.push(ToolCall::Reply { text });
        Some((calls, unsure))
    }

    /// The calls that make the changes, and where the person should look. `None` when one of them can't be.
    fn calls_for(
        &self,
        window_id: &str,
        path: Option<String>,
        changes: &Changes,
        how: &GoOn,
    ) -> Option<(Vec<ToolCall>, Vec<Unsure>)> {
        let Some(path) = path else {
            let known = self.app(window_id)?.available_messages();
            let is_known = |name: &str| known.iter().any(|it| it == name);
            if changes.entries.is_empty()
                || !changes.lines.is_empty()
                || !changes.entries.iter().all(|it| is_known(name_of(&it.msg_type)))
                || !self.can_send(window_id, &changes.entries)
            {
                return None;
            }
            let send = |it: &os_core::Entry| ToolCall::SendMessage {
                window_id: window_id.into(),
                msg_type: it.msg_type.clone(),
                payload: it.payload.clone(),
            };
            let doubts = changes.entries.iter().filter(|it| !it.unsure.trim().is_empty());
            let doubts = doubts.map(|it| Unsure {
                path: None,
                text: first_text(&it.payload),
                beside: Vec::new(),
                why: it.unsure.trim().into(),
            });
            return Some((changes.entries.iter().map(send).collect(), doubts.collect()));
        };
        let area = self.area_of(window_id, &path, how);
        let lines = self.lines_to_edit(&path)?;
        // Tried now, so that nobody is asked about changes that can't be made.
        command_for(path.clone(), &lines, &changes.lines, area.as_ref()).ok()?;
        let doubts = changes.lines.iter().filter(|it| !it.unsure.trim().is_empty());
        let doubts = doubts.map(|it| Unsure {
            path: Some(path.clone()),
            text: if it.new.is_empty() { it.old.clone() } else { it.new.join("\n") },
            beside: Vec::new(),
            why: it.unsure.trim().into(),
        });
        let doubts = doubts.collect();
        Some((vec![ToolCall::ChangeLines { path, changes: changes.lines.clone() }], doubts))
    }

    /// A step of the quick answer failed, so the usual agent goes on, unless the person said no.
    pub(super) fn fail_to_go_on(&mut self, id: &str, is_refused: bool) {
        let Some(task) = self.harness.task(id) else { return };
        if task.prompt.goes_on.is_none() || task.turns != 1 {
            return;
        }
        // No model knows this call.
        task.history.retain(|(call, _)| {
            !matches!(call, ToolCall::ChangeLines { .. } | ToolCall::FillCells { .. })
        });
        self.change_run(id, |run| run.unsure.clear());
        if is_refused {
            let said = tr("Then everything stays as it is.").to_string();
            self.change_run(id, |run| run.reply = said);
            self.end_task(id, None);
            // An app shows a change before it asks whether it may save it.
            if self.changes_of_run(id).0
                && let Err(error) = self.take_back(id, &[id.to_string()], 0, &Actor::Human)
            {
                self.show_error("", error.to_string());
            }
        }
    }

    /// All that a request did which goes on with the work of the person is one step for undo.
    pub(super) fn join_steps_of(&mut self, id: &str) {
        if !self.harness.run(id).is_some_and(|run| run.goes_on) {
            return;
        }
        if let Err(error) = self.history.join_run(self.store.as_mut(), id) {
            self.show_error("", error.to_string());
        }
    }

    /// Carries out [`ToolCall::ChangeLines`].
    pub(super) fn change_lines(
        &self,
        id: &str,
        path: &str,
        changes: &[LineChange],
    ) -> Result<os_core::Command, String> {
        let task = self.harness.tasks.iter().find(|task| task.id == id);
        let prompt = task.map(|task| &task.prompt);
        let Some((window_id, how)) =
            prompt.and_then(|it| Some((&it.window_id, it.goes_on.as_ref()?)))
        else {
            return Err("only SalmOS itself uses this. Use `fs_ops` with `edit`".into());
        };
        let lines = self.lines_to_edit(path).ok_or_else(|| format!("`{path}` is no text"))?;
        command_for(path.into(), &lines, changes, self.area_of(window_id, path, how).as_ref())
    }
}

/// `remove` of `remove:3`.
fn name_of(msg_type: &str) -> &str {
    msg_type.split(':').next().unwrap_or_default()
}

/// What a person would look for in the window.
fn first_text(payload: &Value) -> String {
    let texts = payload.as_object().into_iter().flatten();
    let mut texts = texts.filter(|(name, _)| *name != "arg").filter_map(|(_, it)| it.as_str());
    texts.next().map_or_else(|| payload.to_string(), String::from)
}

/// The answer to the person: how much, what to look at, and what the model says about it.
fn in_words(what: &str, changes: &Changes, unsure: &[Unsure]) -> String {
    let lines: usize = changes.lines.iter().map(|it| it.new.len().max(1)).sum();
    let mut text = match lines + changes.entries.len() {
        1 => tr_with("Went on in {what}: 1 change.", &[("what", &what)]),
        count => {
            tr_with("Went on in {what}: {count} changes.", &[("what", &what), ("count", &count)])
        }
    };
    let note = changes.note.trim();
    if !note.is_empty() {
        text = format!("{text} {note}");
    }
    if !unsure.is_empty() {
        text = format!("{text}\n\n{}", tr("Please look at this:"));
        for it in unsure {
            text = format!("{text}\n- {}: {}", cut_line(&it.text, MAX_DOUBT), it.why);
        }
    }
    text
}

#[cfg(test)]
#[path = "tests/going_on.rs"]
mod tests;
