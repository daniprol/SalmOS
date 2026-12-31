//! A model finds the entries for a window: in files that the person dropped on it, or in rows whose names don't fit.
//!
//! It is a request like "Go on with the rest" (see `going_on`): one quick question without tools for each file, and the
//! answers become messages to the app. So the mode, the questions, the costs, the marks and Undo are the usual ones.
//!
//! - The model names only the values. It can send nothing but the one message that the app takes, with its fields.
//! - Of rows it sees the first few, and answers with one entry whose values are templates such as `{Total}`. SalmOS fills
//!   them, so that all values stay as they are to the letter, and a thousand rows cost as much as one.
//! - Each entry gets a mark that says which file it is from, and plain code looks for what is often wrong.

use os_core::language::spoken;
use os_core::{
    Entry, GivenRow, MarkSource, OsError, Outcome, Remark, Source, StepKind, ToolCall, Values,
    how_many, is_table, rows_in_table, tr, tr_with,
};
use serde_json::{Value, json};

use super::found::{Found, Part, ask_all, doubts_about, name_of};
use super::going_on::{doubts_in_words, first_text};
use super::inspect::shorten_state;
use super::task::Wait;
use crate::jobs::JobResult;
use crate::origin::add_all;
use crate::runtime::Runtime;

/// How many files are read at the same time, when the brain can be there more than once.
const AT_ONCE: usize = 4;

/// What the person wants in a window.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Wanted {
    /// The message that the app gets for each entry, such as `add`.
    pub message: String,
    /// What belongs into it.
    pub fields: Vec<String>,
    /// Rows from another window.
    pub rows: Vec<Values>,
    /// Files in the workspace.
    pub files: Vec<String>,
}

/// For whoever has rows already.
impl Wanted {
    pub fn of_rows(message: String, fields: Vec<String>, rows: Vec<GivenRow>) -> Self {
        let rows = rows.into_iter().map(|row| row.values).collect();
        Wanted { message, fields, rows, files: Vec::new() }
    }
}

impl Runtime {
    /// Asks for the entries. Returns false when there is nothing to ask about.
    pub(super) fn look_for_entries(&mut self, id: &str) -> Result<bool, OsError> {
        let Some(task) = self.harness.task(id) else { return Ok(false) };
        let window_id = task.prompt.window_id.clone();
        let Some(wanted) = task.prompt.wanted.clone() else { return Ok(false) };
        let mut parts = Vec::new();
        if !wanted.rows.is_empty() {
            parts.push(Part { file: None, rows: wanted.rows.clone(), content: None });
        }
        for path in &wanted.files {
            parts.push(self.part_of(path)?);
        }
        if parts.is_empty() {
            return Ok(false);
        }
        let state = self.state_for_entries(&window_id, &wanted);
        let missing = || OsError::Brain("the agent was disconnected".into());
        let mut brains = vec![self.harness.brain_of(id).ok_or_else(missing)?];
        brains.extend((1..parts.len().min(AT_ONCE)).map_while(|_| self.harness.another_brain()));
        let mut foreign = self.foreign_in(&window_id);
        let from_file = |path: &String| Source::File { path: path.clone() };
        add_all(&mut foreign, wanted.files.iter().map(from_file).collect());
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
        let doing = if wanted.files.is_empty() {
            tr("Looking what goes where")
        } else {
            tr("Reading the files")
        };
        self.begin_step(id, StepKind::Think, doing.into(), wanted.files.join(", "));
        let task_id = id.to_string();
        self.jobs.spawn(
            move || ask_all(brains, &state, parts),
            move |found| {
                let (found, usage) = found.unwrap_or_default();
                JobResult::Found { task_id, window_id, found, usage }
            },
        );
        Ok(true)
    }

    /// The rows of a table are read here. The others take time.
    fn part_of(&self, path: &str) -> Result<Part, OsError> {
        let file = Some(path.to_string());
        if is_table(path) {
            let rows = rows_in_table(&self.workspace.read(path)?);
            if !rows.is_empty() {
                let rows = rows.into_iter().map(|row| row.values).collect();
                return Ok(Part { file, rows, content: None });
            }
        }
        Ok(Part { file, rows: Vec::new(), content: Some(self.content_of(path)?) })
    }

    fn state_for_entries(&self, window_id: &str, wanted: &Wanted) -> Value {
        let app = self.app(window_id);
        let name = name_of(&wanted.message);
        let fields = app.and_then(|app| app.message_fields().remove(name));
        let mut state = json!({
            "window": self.title_of(window_id),
            "message": name,
            "fields": fields.unwrap_or_default(),
            "model": app.map(|app| shorten_state(&app.state_json())),
            "did": self.just_did(window_id),
        });
        if !spoken().is_default() {
            state["language"] = json!(format!("{:?}", spoken()));
        }
        state
    }

    /// The answers to all of the questions. When there is none that can be used, the usual agent begins, unless the model
    /// says that there is nothing to find.
    pub(crate) fn take_found(&mut self, id: &str, found: Vec<Found>) {
        self.forget_single_grants(id);
        let Some(task) = self.harness.task(id) else { return };
        task.waiting_for = Wait::Nothing;
        let window_id = task.prompt.window_id.clone();
        let Some(wanted) = task.prompt.wanted.clone() else { return };
        self.end_thinking(id);

        let mut entries: Vec<(Entry, Option<MarkSource>)> = Vec::new();
        let (mut notes, mut unsure, mut has_reason) = (Vec::new(), Vec::new(), false);
        for part in found {
            let name = part.file.as_deref().map(|path| path.rsplit('/').next().unwrap_or(path));
            let about = |words: &str| name.map_or(words.into(), |name| format!("{name}: {words}"));
            match part.entries(&wanted) {
                Ok((all, note)) => {
                    notes.extend(Some(note.trim()).filter(|it| !it.is_empty()).map(about));
                    let source =
                        part.file.clone().map(|path| MarkSource { path, ..MarkSource::default() });
                    for entry in all {
                        unsure.extend(doubts_about(&entry, &part.words));
                        entries.push((entry, source.clone()));
                    }
                }
                Err(Some(reason)) => {
                    has_reason = true;
                    notes.push(about(&reason));
                }
                Err(None) => notes.push(about(tr("The answer about this could not be used."))),
            }
        }
        let title = self.title_of(&window_id);
        let mut calls = Vec::new();
        let mut text = if entries.is_empty() {
            if !has_reason {
                return;
            }
            tr("I found nothing to add.").to_string()
        } else {
            let all: Vec<Entry> = entries.iter().map(|(entry, _)| entry.clone()).collect();
            if !self.can_send(&window_id, &all) {
                return;
            }
            tr_with(
                "Added {rows} to {place}.",
                &[("rows", &how_many(all.len())), ("place", &title)],
            )
        };
        for (entry, source) in entries {
            if let Some(source) = source {
                self.remark_source(id, &window_id, &entry, source);
            }
            let Entry { msg_type, payload, .. } = entry;
            calls.push(ToolCall::SendMessage { window_id: window_id.clone(), msg_type, payload });
        }
        for note in notes {
            text = format!("{text}\n- {note}");
        }
        text = format!("{text}{}", doubts_in_words(&unsure));
        self.change_run(id, |run| run.unsure = unsure);
        calls.push(ToolCall::Reply { text });
        if let Some(task) = self.harness.task(id) {
            task.calls = calls.into();
        }
    }

    /// The mark of the entry says which file it is from.
    fn remark_source(&mut self, run: &str, window_id: &str, entry: &Entry, source: MarkSource) {
        let value = first_text(&entry.payload);
        let texts = entry.payload.as_object().into_iter().flat_map(|it| it.values());
        let texts = texts.filter_map(Value::as_str).filter(|it| !it.is_empty() && *it != value);
        let beside = texts.map(String::from).collect();
        let remark =
            Remark { value: value.clone(), beside, source: Some(source), ..Remark::default() };
        self.remark(run, window_id, remark);
    }
}
