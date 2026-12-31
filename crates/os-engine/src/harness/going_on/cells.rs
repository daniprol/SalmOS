//! The rest of a column, see [`Quick::Fill`](os_core::Quick::Fill). The model gets the rows with their numbers and answers
//! with new cells for them. SalmOS decides which cells can change, so a wrong answer never gets anywhere else.

use std::collections::BTreeSet;

use os_core::language::spoken;
use os_core::{Cells, Command, Fill, FilledRow, OsError, ToolCall, Unsure, tr, tr_with};
use serde_json::{Value, json};

use super::GoOn;
use super::state::MOST_BYTES;
use crate::documents::AskedRow;
use crate::harness::edits::edit_all;
use crate::permissions::paths::is_private;
use crate::runtime::Runtime;

/// What the model gets, and what SalmOS has to remember about it.
pub(super) struct Question {
    pub state: Value,
    /// The windows that it is from.
    pub shown: Vec<String>,
    /// The rows as they are now, when it is about cells.
    pub asked: Vec<AskedRow>,
}

impl Runtime {
    /// Whether the agent can be asked about a file in this window now.
    pub(crate) fn can_ask_about_file(&self, window_id: &str, path: &str) -> bool {
        self.has_agent()
            && self.harness.paused.is_none()
            && !self.is_closed_to_models(window_id)
            && !is_private(path)
    }

    /// The question about the empty cells.
    pub(super) fn state_to_fill(
        &mut self,
        window_id: &str,
        fill: &Fill,
    ) -> Result<Option<Question>, OsError> {
        let Some(document) = self.documents.shown_to(window_id, &fill.path) else {
            return Ok(None);
        };
        let way = document.to_fill(fill)?;
        let (mut state, asked) = document.rows_to_fill(fill, &way)?;
        if way.columns.is_empty() || asked.is_empty() || is_private(&fill.path) {
            return Ok(None);
        }
        state["did"] = json!(self.just_did(window_id));
        if !spoken().is_default() {
            state["language"] = json!(format!("{:?}", spoken()));
        }
        let room = MOST_BYTES.checked_sub(state.to_string().len());
        let Some(room) = room else { return Ok(None) };
        let (beside, mut shown) = self.beside(window_id, room);
        state["beside"] = beside;
        shown.push(window_id.into());
        Ok(Some(Question { state, shown, asked }))
    }

    /// What the answer changes, and what the person hears about it. `None` when it is no use.
    pub(super) fn calls_to_fill(
        &self,
        window_id: &str,
        fill: &Fill,
        answer: &Cells,
        asked: &[AskedRow],
    ) -> Option<(Vec<ToolCall>, Vec<Unsure>)> {
        let document = self.documents.shown_to(window_id, &fill.path)?;
        let way = document.to_fill(fill).ok()?;
        let mut answered = BTreeSet::new();
        let is_fine = |row: &FilledRow| {
            let is_asked = asked.iter().any(|it| it.row + 1 == row.row);
            // A formula can read other places. Those of the person are copied without a model.
            let is_text = !row.text.iter().any(|text| text.trim_start().starts_with('='));
            is_asked && is_text && answered.insert(row.row)
        };
        if !answer.cells.iter().all(is_fine) {
            return None;
        }
        let (mut cells, mut unsure) = (Vec::new(), Vec::new());
        let (mut filled, mut empty, mut moved) = (0, 0, 0);
        for asked in asked {
            let new = answer.cells.iter().find(|it| it.row == asked.row + 1);
            if !document.is_as_before(fill, asked) {
                moved += 1;
                continue;
            }
            if new.is_none_or(|new| new.text.iter().all(|text| text.trim().is_empty())) {
                empty += 1;
            } else {
                filled += 1;
            }
            let Some(new) = new else { continue };
            if !new.unsure.trim().is_empty() {
                unsure.push(doubt(fill, asked, new, &way.columns));
            }
            cells.push(new.clone());
        }
        if !cells.is_empty() && cells.iter().any(|row| row.text.len() != way.columns.len()) {
            return None;
        }
        let mut words = Vec::new();
        let mut add = |count: usize, one: String, many: String| match count {
            0 => {}
            1 => words.push(one),
            _ => words.push(many),
        };
        add(
            filled,
            tr("Filled 1 row like your examples.").into(),
            tr_with("Filled {count} rows like your examples.", &[("count", &filled)]),
        );
        add(
            empty,
            tr("1 row stays empty.").into(),
            tr_with("{count} rows stay empty.", &[("count", &empty)]),
        );
        add(
            moved,
            tr("1 row has changed in the meantime, so it stays as it is.").into(),
            tr_with(
                "{count} rows have changed in the meantime, so they stay as they are.",
                &[("count", &moved)],
            ),
        );
        add(
            way.left,
            tr("1 more row is left. Press Ctrl+E to go on.").into(),
            tr_with("{count} more rows are left. Press Ctrl+E to go on.", &[("count", &way.left)]),
        );
        words.extend(Some(answer.note.trim().to_string()).filter(|note| !note.is_empty()));
        let mut text = words.join(" ");
        if !unsure.is_empty() {
            text = format!("{text}\n\n{}", tr("Please look at this:"));
        }
        for row in cells.iter().filter(|row| !row.unsure.trim().is_empty()) {
            let new: Vec<&str> =
                row.text.iter().map(|it| it.trim()).filter(|it| !it.is_empty()).collect();
            let new = if new.is_empty() { String::new() } else { format!("{}. ", new.join(", ")) };
            text = format!("{text}\n- {}: {new}{}", row.row, row.unsure.trim());
        }
        let mut calls = vec![ToolCall::Reply { text }];
        if !cells.is_empty() {
            calls.insert(0, ToolCall::FillCells { fill: fill.clone(), cells });
        }
        Some((calls, unsure))
    }

    /// Carries out [`ToolCall::FillCells`].
    pub(in crate::harness) fn command_to_fill(
        &self,
        id: &str,
        fill: &Fill,
        cells: &[FilledRow],
    ) -> Result<Command, String> {
        let task = self.harness.tasks.iter().find(|task| task.id == id);
        let window = task.filter(|it| it.prompt.goes_on == Some(GoOn::Cells(fill.clone())));
        let Some(window) = window.map(|it| &it.prompt.window_id) else {
            return Err("only SalmOS itself uses this. Use the messages of the window".into());
        };
        let document = self.documents.shown_to(window, &fill.path);
        let document = document.ok_or_else(|| format!("`{}` is not open", fill.path))?;
        let steps = document.steps_to_fill(fill, cells).map_err(|error| error.to_string())?;
        if steps.is_empty() {
            return Err("nothing would change".into());
        }
        Ok(edit_all(fill.path.clone(), steps))
    }
}

/// Where the person should look: the new cell, or the row when it stays empty.
fn doubt(fill: &Fill, asked: &AskedRow, new: &FilledRow, columns: &[usize]) -> Unsure {
    // A cell with quotes is written in another way in the file.
    let is_plain = |it: &&String| !it.trim().is_empty() && !it.contains(['"', '\n']);
    let others = asked.words.iter().enumerate().filter(|(at, _)| !columns.contains(at));
    let mut beside: Vec<String> = others.map(|(_, it)| it).filter(is_plain).cloned().collect();
    let text = new.text.iter().find(|text| !text.trim().is_empty()).cloned();
    let text = text.or_else(|| (!beside.is_empty()).then(|| beside.remove(0))).unwrap_or_default();
    Unsure { path: Some(fill.path.clone()), text, beside, why: new.unsure.trim().into() }
}
