//! A model finds the entries for a window: in files that the person dropped on it, or in rows whose names don't fit.
//!
//! It is a request like "Go on with the rest" (see `going_on`): one quick question without tools for each file, and the
//! answers become messages to the app. So the mode, the questions, the costs, the marks and Undo are the usual ones.
//!
//! - The model names only the values. It can send nothing but the one message that the app takes, with its fields.
//! - Of rows it sees the first few, and answers with one entry whose values are templates such as `{Total}`. SalmOS fills
//!   them, so that all values stay as they are to the letter, and a thousand rows cost as much as one.
//! - Each entry gets a mark that says which file it is from, and plain code looks for what is often wrong.

use os_core::doubts::{two_readings, wrong_account};
use os_core::language::spoken;
use os_core::{
    Changes, Entry, GivenRow, MarkSource, OsError, Outcome, PictureForModel, Quick, QuickAnswer, Remark, Source,
    StepKind, ToolCall, Unsure, Usage, Values, how_many, is_table, rows_in_table, tr, tr_with,
};
use serde_json::{Value, json};

use super::connection::SharedBrain;
use super::going_on::{doubts_in_words, first_text};
use super::inspect::shorten_state;
use super::task::Wait;
use super::cut;
use crate::effects::paper::Content;
use crate::jobs::JobResult;
use crate::origin::add_all;
use crate::runtime::Runtime;

/// How many files are read at the same time, when the brain can be there more than once.
const AT_ONCE: usize = 4;
/// How many rows show the model what is in the columns.
const ROWS_SHOWN: usize = 8;
/// How much of a file the model gets, in letters.
const MOST_OF_FILE: usize = 60_000;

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

/// One question, about one file or about rows.
struct Part {
    file: Option<String>,
    rows: Vec<Values>,
    content: Option<Content>,
}

/// What came of it.
pub struct Found {
    file: Option<String>,
    /// The words of the file, for the checks. Empty for a photo.
    words: String,
    rows: Vec<Values>,
    changes: Result<Changes, OsError>,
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
        let doing = if wanted.files.is_empty() { tr("Looking what goes where") } else { tr("Reading the files") };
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
                    let source = part.file.clone().map(|path| MarkSource { path, ..MarkSource::default() });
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
            tr_with("Added {rows} to {place}.", &[("rows", &how_many(all.len())), ("place", &title)])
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
        let remark = Remark { value: value.clone(), beside, source: Some(source), ..Remark::default() };
        self.remark(run, window_id, remark);
    }
}

impl Found {
    /// The entries, and what the model says about them. Fails with the reason when there is nothing to find, or
    /// without one when the answer is no use.
    fn entries(&self, wanted: &Wanted) -> Result<(Vec<Entry>, String), Option<String>> {
        let changes = self.changes.as_ref().map_err(|_| None)?;
        let reason = changes.cant.trim();
        if !reason.is_empty() && changes.is_empty() {
            return Err(Some(reason.into()));
        }
        let fits = |entry: &Entry| {
            let has_only_fields = entry.payload.as_object().is_some_and(|payload| {
                !payload.is_empty() && payload.keys().all(|name| wanted.fields.contains(name))
            });
            name_of(&entry.msg_type) == name_of(&wanted.message) && has_only_fields
        };
        if changes.entries.is_empty() || !changes.lines.is_empty() || !changes.entries.iter().all(fits) {
            return Err(None);
        }
        let mut entries = match (self.rows.as_slice(), changes.entries.as_slice()) {
            ([], all) => all.to_vec(),
            (rows, [template]) => {
                let filled = |row| {
                    let payload = filled(&template.payload, row)?;
                    Some(Entry { payload, ..template.clone() })
                };
                rows.iter().map(filled).collect::<Option<Vec<_>>>().ok_or(None)?
            }
            _ => return Err(None),
        };
        // A doubt about the template is one doubt, and not one for each row.
        let mut note = changes.note.clone();
        if !self.rows.is_empty() {
            let doubt = std::mem::take(&mut entries[0].unsure);
            entries.iter_mut().for_each(|entry| entry.unsure.clear());
            note = [note.trim(), doubt.trim()].join(" ");
        }
        // The part behind `:` belongs to the app.
        entries.iter_mut().for_each(|entry| entry.msg_type.clone_from(&wanted.message));
        Ok((entries, note))
    }
}

fn ask_all(
    mut brains: Vec<SharedBrain>,
    state: &Value,
    parts: Vec<Part>,
) -> (Vec<Found>, Vec<Usage>) {
    brains.truncate(parts.len());
    let count = brains.len();
    let mut shares: Vec<Vec<(usize, Part)>> = (0..count).map(|_| Vec::new()).collect();
    for (at, part) in parts.into_iter().enumerate() {
        shares[at % count].push((at, part));
    }
    let answer = |brain: SharedBrain, share: Vec<(usize, Part)>| -> Vec<_> {
        share.into_iter().map(|(at, part)| (at, ask(&brain, state.clone(), part))).collect()
    };
    let mut all: Vec<_> = std::thread::scope(|scope| {
        let ask = |(brain, share)| scope.spawn(move || answer(brain, share));
        let threads: Vec<_> = brains.into_iter().zip(shares).map(ask).collect();
        threads.into_iter().flat_map(|it| it.join().unwrap_or_default()).collect()
    });
    all.sort_by_key(|(at, _)| *at);
    let (found, usage): (Vec<_>, Vec<_>) = all.into_iter().map(|(_, it)| it).unzip();
    (found, usage.into_iter().flatten().collect())
}

fn ask(brain: &SharedBrain, mut state: Value, part: Part) -> (Found, Vec<Usage>) {
    let Part { file, rows, content } = part;
    let mut pictures: Vec<PictureForModel> = Vec::new();
    let mut words = String::new();
    if let Some(row) = rows.first() {
        state["columns"] = json!(row.keys().collect::<Vec<_>>());
        state["rows"] = json!(rows[..rows.len().min(ROWS_SHOWN)]);
    }
    if let Some(content) = content {
        match content() {
            Ok(read) => (words, pictures) = read,
            Err(problem) => {
                let changes = Changes { cant: problem.to_string(), ..Changes::default() };
                return (Found { file, words, rows, changes: Ok(changes) }, Vec::new());
            }
        }
        state["file"] = json!({ "path": file, "text": cut(&words, MOST_OF_FILE) });
    }
    let (answer, usage) = brain
        .call(|brain| (brain.quick(Quick::Entries, &state, &pictures), brain.take_usage()));
    (Found { file, words, rows, changes: answer.and_then(QuickAnswer::changes) }, usage)
}

/// The template with the values of a row. `None` when it has a name that no column has.
fn filled(template: &Value, row: &Values) -> Option<Value> {
    let words = |value: &Value| value.as_str().map_or_else(|| value.to_string(), String::from);
    let fill = |text: &str| -> Option<Value> {
        // Nothing but one column, so the value stays what it is, such as a number.
        if let Some(name) = text.strip_prefix('{').and_then(|it| it.strip_suffix('}'))
            && let Some(value) = row.get(name)
        {
            return Some(value.clone());
        }
        let (mut out, mut rest) = (String::new(), text);
        while let Some((before, after)) = rest.split_once('{') {
            let (name, behind) = after.split_once('}')?;
            out.push_str(before);
            out.push_str(&words(row.get(name)?));
            rest = behind;
        }
        Some(json!(out + rest))
    };
    let fields = template.as_object()?.iter();
    let fields = fields.map(|(name, value)| {
        let value = value.as_str().map_or_else(|| Some(value.clone()), fill)?;
        Some((name.clone(), value))
    });
    fields.collect::<Option<Values>>().map(Value::Object)
}

/// Where the person should look: what the model says, and what plain code finds.
fn doubts_about(entry: &Entry, words: &str) -> Vec<Unsure> {
    let doubt = |text: String, why: String| Unsure { path: None, text, why };
    let said = Some(entry.unsure.trim()).filter(|it| !it.is_empty());
    let mut doubts: Vec<Unsure> =
        said.map(|why| doubt(first_text(&entry.payload), why.into())).into_iter().collect();
    for value in entry.payload.as_object().into_iter().flat_map(|it| it.values()) {
        let Some(value) = value.as_str() else { continue };
        let why = wrong_account(value).or_else(|| two_readings(value, words));
        doubts.extend(why.map(|why| doubt(value.into(), why)));
    }
    doubts
}

fn name_of(msg_type: &str) -> &str {
    msg_type.split(':').next().unwrap_or_default()
}

/// For whoever has rows already.
impl Wanted {
    pub fn of_rows(message: String, fields: Vec<String>, rows: Vec<GivenRow>) -> Self {
        let rows = rows.into_iter().map(|row| row.values).collect();
        Wanted { message, fields, rows, files: Vec::new() }
    }
}

#[cfg(test)]
#[path = "tests/entries.rs"]
mod tests;
