//! The tool `hand_over`: an agent brings rows from one window to another. SalmOS copies the values, so the model neither
//! reads nor writes them, and each one is the same to the letter.
//!
//! The rules are those for the person, see [`os_core::handing`], with these differences: no other model is asked, the
//! agent names what goes where in `names` instead. What it writes goes through the gate like all of its messages. And
//! Mail and chats give nothing to it: only the person takes something out of them.

use std::collections::BTreeMap;

use os_core::document::{as_copied, column_name};
use os_core::{Command, GivenRow, Message, TableChange, UiNode, how_many, is_table, tr_with};
use serde_json::json;

use super::handed_names::{
    clean_names, does_not_fit, entries_of, names_in, only_these, value_for, words_of,
};
use super::handed_rows::{Sheet, sheet_of};
use super::tools::Ran;
use super::{AGENT_CAPABILITIES, agent};
use crate::history::{Author, Step};
use crate::permissions::paths::is_private;
use crate::runtime::Runtime;

const MOST_ROWS: usize = 500;

/// What the call says.
pub(super) struct HandedOver {
    /// A window, or the path of a CSV file.
    pub from: String,
    pub widget: String,
    /// All when it is empty.
    pub rows: Vec<usize>,
    /// Of those, the ones with one of these values in the column with this name.
    pub only: BTreeMap<String, Vec<String>>,
    pub to: String,
    /// The names at the target, each with the column that it gets. See `handed_names.rs`.
    pub names: BTreeMap<String, String>,
}

impl Runtime {
    pub(super) fn hand_over_rows(&mut self, id: &str, what: HandedOver) -> Result<Ran, String> {
        if what.from == what.to {
            return Err("`from` and `to` are the same window".into());
        }
        let is_file = is_table(&what.from) && self.windows.get(&what.from).is_none();
        for window in [&what.from, &what.to].into_iter().skip(usize::from(is_file)) {
            if self.windows.get(window).is_none() {
                return Err(self.explain(os_core::OsError::UnknownWindow(window.clone())));
            }
            if self.is_closed_to_models(window) {
                return Err(format!(
                    "only the person can move something out of `{window}` or into it. Tell them that they can \
                     drag it, or copy it and paste it"
                ));
            }
        }
        let rows = only_these(self.rows_of(&what)?, &what.only)?;
        if rows.len() > MOST_ROWS {
            return Err(format!(
                "these are {} rows, and at most {MOST_ROWS} go at once",
                rows.len()
            ));
        }
        let mut sources =
            if is_file { self.foreign_words(&what.from) } else { self.foreign_in(&what.from) };
        self.learn(id, sources.clone());
        sources.extend(self.harness.foreign_of(id));
        let view = self.view_of(&what.to);
        let takes = match &view {
            Some(UiNode::Window { takes, .. }) => takes.iter().find(|takes| takes.entries).cloned(),
            _ => None,
        };
        if let Some(sheet) = view.as_ref().and_then(sheet_of) {
            return self.append_rows(id, &what, &sheet, &rows);
        }
        let Some(takes) = takes else {
            return Err(format!(
                "`{}` takes no entries. Use its messages with `send_message`",
                what.to
            ));
        };
        let entries = entries_of(&rows, &takes.fields, &what.names)?;
        self.mark_window(&what.to, &sources);
        let count = rows.len();
        let said = Message::new(agent(), &what.to, "os.hand_over", json!({ "count": count }));
        let event = self.log(said).map_err(|error| error.to_string())?;
        let label = tr_with("Add {rows}", &[("rows", &how_many(count))]);
        let step = Step { label, run: Some(id.into()), ..Step::new(&event, "", false) };
        self.send_entries(id, &what.to, &takes.id, entries, step)
    }

    /// Puts the rows below the last one of a table, each value under its name.
    fn append_rows(
        &mut self,
        id: &str,
        what: &HandedOver,
        sheet: &Sheet,
        rows: &[GivenRow],
    ) -> Result<Ran, String> {
        if is_private(&sheet.path) {
            return Err(format!("`{}` is private", sheet.path));
        }
        let cells = self.cells_in(&what.to, sheet)?;
        let used = cells.iter().rposition(|row| row.iter().any(|cell| !cell.trim().is_empty()));
        let known = cells.first().filter(|_| used.is_some());
        let columns: Vec<String> = match known {
            Some(names) => names.clone(),
            None => names_in(rows),
        };
        let names = clean_names(&what.names, &columns, rows)?;
        let mut found = 0;
        let mut text: Vec<String> = Vec::new();
        if known.is_none() {
            text.push(columns.iter().map(|name| as_copied(name)).collect::<Vec<_>>().join("\t"));
        }
        for row in rows {
            let cell = |name: &String| {
                let value = value_for(row, name, &names);
                found += usize::from(value.is_some());
                value.map(|value| as_copied(&words_of(value))).unwrap_or_default()
            };
            text.push(columns.iter().map(cell).collect::<Vec<_>>().join("\t"));
        }
        if found == 0 {
            return Err(does_not_fit(&names_in(rows), &columns));
        }
        let row = used.map_or(1, |last| last + 2);
        let at = if sheet.sheet.is_empty() {
            format!("{}{row}", column_name(0))
        } else {
            format!("'{}'!{}{row}", sheet.sheet, column_name(0))
        };
        let put = TableChange::Put { at, text: text.join("\n") };
        let document =
            self.document_of(&what.to, &sheet.path).map_err(|error| error.to_string())?;
        let steps = document.steps_for(&sheet.sheet, &[put]).map_err(|error| error.to_string())?;
        let command = Command::EditDocument {
            path: sheet.path.clone(),
            steps,
            replace: None,
            table: Vec::new(),
            take_back: None,
            style: None,
            comment: None,
            seen: None,
        };
        let ticket = self.request(Author::run(id), &what.to, command, &AGENT_CAPABILITIES);
        ticket.map(Ran::Later).map_err(|error| error.to_string())
    }
}
