//! Rows, tasks and letters that the person carries from one window to another, see [`os_core::handing`] for the rules.
//!
//! The window that gets them hears of each with a message of its own, as if the person had typed it there. It doesn't
//! hear where they are from, and the other window doesn't hear that somebody took something.
//!
//! - Only the person sends `os.hand_over`. What an agent hands over goes through `harness/handing.rs`.
//! - What they carry goes straight to the window and not on the event bus, because it can be a letter.
//! - What was foreign stays foreign in its new window.
//! - All of it is one step for undo.

use os_core::{
    Capability, Fit, GivenRow, HeldRows, Message, OsError, READABLE, RowsGo, Source, Takes, Target,
    UiNode, is_table, rows_in_table, rows_in_text, tr, where_rows_go,
};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::desktop::Window;
use crate::documents::table::{Table, sheet_in};
use crate::harness::{AgentPrompt, GoOn, Wanted};
use crate::history::Step;
use crate::permissions::may_send;
use crate::runtime::{Cause, Runtime};

/// Nobody drags more than this to an app that hears of each one alone.
const MOST_ROWS: usize = 1000;
/// The message that most apps have for something new.
const ADD: &str = "add";

/// The payload of `os.hand_over`.
#[derive(Deserialize, Default)]
#[serde(default)]
struct HandOver {
    /// The window that they are from. Empty for another program.
    from: String,
    rows: Vec<GivenRow>,
    /// Instead of rows: what was on the clipboard, with a tab between two cells.
    text: String,
    /// The table in `from` that the text was copied from, and its first column there.
    widget: String,
    column: usize,
}

impl Runtime {
    /// `os.hand_over`: the person let go of rows over a window, or pasted them there.
    pub(crate) fn hand_over(&mut self, message: &Message) -> Result<(), OsError> {
        if !may_send(&message.actor, &message.msg_type) {
            return Err(OsError::Denied("only the person carries things between windows".into()));
        }
        let given = HandOver::deserialize(&message.payload)?;
        let (from, to) = (given.from.clone(), message.window_id.clone());
        let desktop = self.desktop();
        let rows = if given.text.is_empty() {
            given.rows
        } else {
            let names = self.names_of_columns(&from, &given.widget, given.column);
            let fields = fields_in(&desktop, &to);
            let mut rows = rows_in_text(&given.text, names.as_deref(), &fields);
            // They copied the names of the columns too.
            let is_name = |(name, value): (&String, &Value)| value == name;
            if names.is_some() && rows.first().is_some_and(|row| row.values.iter().all(is_name)) {
                rows.remove(0);
            }
            rows
        };
        if rows.is_empty() {
            return Ok(());
        }
        if rows.len() > MOST_ROWS {
            return Err(OsError::Invalid(tr("these are too many entries at once").into()));
        }
        let held = HeldRows::new(&from, &rows);
        let go = where_rows_go(&Target::Window(to.clone()), &desktop, &held);
        let [label, _] = go.words(rows.len());
        let (takes, fit) = match go {
            RowsGo::In { takes, fit, .. } => (takes, fit),
            RowsGo::NeedsAgent { .. } => return Err(OsError::Invalid(label)),
            RowsGo::Asked | RowsGo::Nowhere => return Ok(()),
        };
        let sources = if from.is_empty() { Vec::new() } else { self.foreign_in(&from) };
        let is_chat = |app: &dyn os_core::App| app.capabilities().contains(&Capability::Chat);
        if fit == Fit::WithModel && self.app(&from).is_some_and(is_chat) {
            // What others write in a chat is not for a model, only because somebody wants it in a table.
            return Err(OsError::Invalid(
                tr("The names don't fit, and nothing from a chat goes to an agent").into(),
            ));
        }
        self.mark_window(&to, &sources);
        if fit == Fit::WithModel {
            let wanted = Wanted::of_rows(takes.id, takes.fields, rows);
            return self.ask_for_entries(&to, label, wanted, sources).map(|_| ());
        }
        let count = json!({ "count": rows.len() });
        let event = self.log(Message { payload: count, ..message.clone() })?;
        let step = Step { label, ..Step::new(&event, "", false) };
        self.history.end_future(self.store.as_mut())?;
        self.add_entries(&to, &takes, &rows, &step)
    }

    /// Tells the app of each row. All of them have to fit.
    pub(crate) fn add_entries(
        &mut self,
        window_id: &str,
        takes: &Takes,
        rows: &[GivenRow],
        step: &Step,
    ) -> Result<(), OsError> {
        for row in rows {
            let missing = || OsError::Invalid(tr("the names don't fit any more").into());
            let entry = row.entry(&takes.fields).ok_or_else(missing)?;
            let message = entry_message(&step.actor, window_id, &takes.id, entry);
            let message = self.for_part(message)?;
            self.enqueue(message, Cause::Handed(step.clone()));
        }
        Ok(())
    }

    /// A model finds out what goes where. The answer is a request like any other, see `harness/entries.rs`.
    pub(crate) fn ask_for_entries(
        &mut self,
        window_id: &str,
        label: String,
        wanted: Wanted,
        foreign: Vec<Source>,
    ) -> Result<String, OsError> {
        let input = (!wanted.rows.is_empty()).then(|| json!(wanted.rows).to_string());
        let prompt = AgentPrompt {
            window_id: window_id.into(),
            prompt: label,
            given: wanted.files.clone(),
            input,
            by_person: true,
            foreign,
            goes_on: Some(GoOn::Entries),
            wanted: Some(wanted),
            ..AgentPrompt::default()
        };
        self.ask_agent(prompt, false)
    }

    /// The rows of files that need no model: all of them are tables whose names fit.
    pub(crate) fn rows_in_files(&self, takes: &Takes, paths: &[String]) -> Option<Vec<GivenRow>> {
        let mut rows = Vec::new();
        for path in paths {
            let text = is_table(path).then(|| self.workspace.read(path).ok()).flatten()?;
            rows.extend(rows_in_table(&text));
        }
        let fits = !rows.is_empty()
            && rows.len() <= MOST_ROWS
            && rows.iter().all(|row| row.entry(&takes.fields).is_some());
        fits.then_some(rows)
    }

    /// A model looks for entries in files that are in the workspace now.
    pub(crate) fn ask_about_files(
        &mut self,
        window_id: &str,
        takes: &Takes,
        paths: &[String],
        label: &str,
    ) -> Result<String, OsError> {
        let (message, fields) = (takes.id.clone(), takes.fields.clone());
        let wanted = Wanted { message, fields, files: paths.to_vec(), ..Wanted::default() };
        self.ask_for_entries(window_id, label.into(), wanted, Vec::new())
    }

    /// The first row of a table document has the names of its columns.
    fn names_of_columns(&self, window: &str, widget: &str, column: usize) -> Option<Vec<String>> {
        if widget.is_empty() {
            return None;
        }
        let (path, sheet, _) = self.shown_in(window, widget).ok()?;
        let lines = self.document_of(window, &path).ok()?.lines();
        let table = Table::of(lines, &sheet_in(lines, &sheet).ok()?);
        let first = table.rows().into_iter().next()?;
        Some(table.cells(&first).split_off(column.min(table.cells(&first).len())))
    }

    /// Completes what an app says that it takes: the names of the fields, and the files that can become entries. An app
    /// that says nothing still takes rows, when it has a message for something new. When it also says what belongs into it,
    /// it takes files too.
    pub(crate) fn fill_takes(&self, window: &Window, view: &mut UiNode) {
        let UiNode::Window { takes, .. } = view else { return };
        if window.trial.is_some() {
            return;
        }
        for takes in takes.iter_mut().filter(|takes| takes.entries) {
            takes.fields = self.fields_of(&window.id, &takes.id);
            if takes.endings.is_empty() {
                takes.endings = READABLE.map(String::from).into();
            }
        }
        if takes.is_empty() {
            let mut fields = self.fields_of(&window.id, ADD);
            let endings = if fields.is_empty() { &[][..] } else { &READABLE[..] };
            let endings = endings.iter().map(|it| it.to_string()).collect();
            if fields.is_empty() && matches!(view.find(ADD), Some(UiNode::Input { .. })) {
                fields.push("value".into());
            }
            let UiNode::Window { takes, .. } = view else { return };
            if !fields.is_empty() {
                takes.push(Takes {
                    id: ADD.into(),
                    entries: true,
                    fields,
                    endings,
                    ..Takes::default()
                });
            }
        }
    }

    fn fields_of(&self, window_id: &str, id: &str) -> Vec<String> {
        let message = entry_message(&os_core::Actor::Human, window_id, id, json!({}));
        let Ok(message) = self.for_part(message) else { return Vec::new() };
        let fields = self.app(&message.window_id).map(|app| app.message_fields());
        let fields = fields.and_then(|mut fields| fields.remove(&message.msg_type));
        fields.map(|fields| fields.into_keys().collect()).unwrap_or_default()
    }
}

fn fields_in(desktop: &os_core::Desktop, window_id: &str) -> Vec<String> {
    let window = desktop.windows.iter().find(|window| window.id() == Some(window_id));
    let Some(UiNode::Window { takes, .. }) = window else { return Vec::new() };
    takes.iter().find(|takes| takes.entries).map(|it| it.fields.clone()).unwrap_or_default()
}

/// The part of an id behind `:` is the `arg`, as for a widget.
pub(crate) fn entry_message(
    actor: &os_core::Actor,
    window_id: &str,
    id: &str,
    mut entry: Value,
) -> Message {
    let (msg_type, arg) = id.split_once(':').map_or((id, None), |(name, arg)| (name, Some(arg)));
    if let Some(arg) = arg {
        entry["arg"] = json!(arg);
    }
    Message::new(actor.clone(), window_id, msg_type, entry)
}
