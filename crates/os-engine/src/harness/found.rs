//! The questions about entries, one for each file, and what the answers are worth. See `entries.rs`.

use os_core::doubts::{two_readings, wrong_account};
use os_core::{
    Changes, Entry, OsError, PictureForModel, Quick, QuickAnswer, Unsure, Usage, Values,
};
use serde_json::{Value, json};

use super::connection::SharedBrain;
use super::cut;
use super::entries::Wanted;
use super::going_on::first_text;
use crate::effects::paper::Content;

/// How many rows show the model what is in the columns.
const ROWS_SHOWN: usize = 8;
/// How much of a file the model gets, in letters.
const MOST_OF_FILE: usize = 60_000;

/// One question, about one file or about rows.
pub(super) struct Part {
    pub(super) file: Option<String>,
    pub(super) rows: Vec<Values>,
    pub(super) content: Option<Content>,
}

/// What came of it.
pub struct Found {
    pub(super) file: Option<String>,
    /// The words of the file, for the checks. Empty for a photo.
    pub(super) words: String,
    pub(super) rows: Vec<Values>,
    pub(super) changes: Result<Changes, OsError>,
}

impl Found {
    /// The entries, and what the model says about them. Fails with the reason when there is nothing to find, or
    /// without one when the answer is no use.
    pub(super) fn entries(&self, wanted: &Wanted) -> Result<(Vec<Entry>, String), Option<String>> {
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
        if changes.entries.is_empty()
            || !changes.lines.is_empty()
            || !changes.entries.iter().all(fits)
        {
            return Err(None);
        }
        let mut entries = match (self.rows.as_slice(), changes.entries.as_slice()) {
            ([], all) => all.to_vec(),
            (rows, [template]) => {
                let filled = |row: &Values| {
                    let payload = filled(&template.payload, row)?;
                    Some(Entry { payload, ..template.clone() })
                };
                let all = |rows: &[Values]| rows.iter().map(filled).collect::<Option<Vec<_>>>();
                all(rows).or_else(|| all(&named_by_the_first(rows)?)).ok_or(None)?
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

pub(super) fn ask_all(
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
    let (answer, usage) =
        brain.call(|brain| (brain.quick(Quick::Entries, &state, &pictures), brain.take_usage()));
    (Found { file, words, rows, changes: answer.and_then(QuickAnswer::changes) }, usage)
}

/// Rows from another program often begin with the names of their columns, and only the model saw that. Then the names in
/// its answer are the values of the first row.
fn named_by_the_first(rows: &[Values]) -> Option<Vec<Values>> {
    let (names, rows) = rows.split_first().filter(|(_, rows)| !rows.is_empty())?;
    let named = |row: &Values| {
        let value = |(column, name): (&String, &Value)| {
            Some((name.as_str()?.trim().to_string(), row.get(column)?.clone()))
        };
        names.iter().filter_map(value).collect()
    };
    Some(rows.iter().map(named).collect())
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
pub(super) fn doubts_about(entry: &Entry, words: &str) -> Vec<Unsure> {
    let doubt = |text: String, why: String| Unsure { path: None, text, beside: Vec::new(), why };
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

pub(super) fn name_of(msg_type: &str) -> &str {
    msg_type.split(':').next().unwrap_or_default()
}
