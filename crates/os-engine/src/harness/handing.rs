//! The tool `hand_over`: an agent brings rows from one window to another. SalmOS copies the values, so the model neither
//! reads nor writes them, and each one is the same to the letter.
//!
//! The rules are those for the person, see [`os_core::handing`], with these differences: no other model is asked, the
//! agent names what goes where in `names` instead. What it writes goes through the gate like all of its messages. And
//! Mail and chats give nothing to it: only the person takes something out of them.

use std::collections::BTreeMap;

use os_core::document::{as_copied, column_name};
use os_core::{
    Command, DocumentLook, GivenRow, Message, TableChange, Takes, UiNode, Values, how_many, rows_given,
    tr_with,
};
use serde_json::{Value, json};

use super::tools::Ran;
use super::{AGENT_CAPABILITIES, agent};
use crate::desktop::Window;
use crate::documents::table::{Table, sheet_in};
use crate::history::{Author, Step};
use crate::permissions::paths::is_private;
use crate::runtime::Runtime;

const MOST_ROWS: usize = 500;

/// What the call says.
pub(super) struct HandedOver {
    pub from: String,
    pub widget: String,
    /// All when it is empty.
    pub rows: Vec<usize>,
    pub to: String,
    /// The names at the target, each with the column that it gets.
    pub names: BTreeMap<String, String>,
}

/// A table document in a window.
struct Sheet {
    path: String,
    sheet: String,
}

impl Runtime {
    pub(super) fn hand_over_rows(&mut self, id: &str, what: HandedOver) -> Result<Ran, String> {
        if what.from == what.to {
            return Err("`from` and `to` are the same window".into());
        }
        for window in [&what.from, &what.to] {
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
        let rows = self.rows_of(&what)?;
        if rows.len() > MOST_ROWS {
            return Err(format!("these are {} rows, and at most {MOST_ROWS} go at once", rows.len()));
        }
        let mut sources = self.foreign_in(&what.from);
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
        let entries: Result<Vec<Value>, String> =
            rows.iter().map(|row| entry_of(row, &takes, &what.names)).collect();
        let entries = entries?;
        self.mark_window(&what.to, &sources);
        let count = rows.len();
        let said = Message::new(agent(), &what.to, "os.hand_over", json!({ "count": count }));
        let event = self.log(said).map_err(|error| error.to_string())?;
        let label = tr_with("Add {rows}", &[("rows", &how_many(count))]);
        let step = Step { label, run: Some(id.into()), ..Step::new(&event, "", false) };
        self.send_entries(id, &what.to, &takes.id, entries, step)
    }

    fn view_of(&self, window_id: &str) -> Option<UiNode> {
        let window: &Window = self.windows.get(window_id)?;
        Some(self.window_view(window, false, false))
    }

    fn rows_of(&self, what: &HandedOver) -> Result<Vec<GivenRow>, String> {
        let view = self.view_of(&what.from).ok_or("the window is gone")?;
        let node = view.find(&what.widget);
        if let Some(sheet) = node.and_then(sheet_of) {
            return self.rows_of_sheet(&what.from, &sheet, &what.rows);
        }
        let count = match node {
            Some(UiNode::List { items, .. }) => items.len(),
            Some(UiNode::Table { rows, .. }) => rows.len(),
            Some(UiNode::Checkbox { .. }) => 1,
            _ => 0,
        };
        let all = (0..count).collect();
        let wanted = if what.rows.is_empty() { all } else { what.rows.clone() };
        if let Some(missing) = wanted.iter().find(|row| **row >= count && count > 0) {
            return Err(format!("`{}` has {count} rows, from 0, and no row {missing}", what.widget));
        }
        node.and_then(|node| rows_given(node, &wanted)).ok_or_else(|| {
            let known: Vec<&str> =
                all_in(&view).into_iter().filter(|it| is_source(it)).filter_map(UiNode::id).collect();
            let (widget, window) = (&what.widget, &what.from);
            format!("`{widget}` in `{window}` has no rows. These widgets have some: {}", known.join(", "))
        })
    }

    /// Rows of a CSV or Excel file, with the numbers that people see. The first one has the names.
    fn rows_of_sheet(&self, window: &str, sheet: &Sheet, wanted: &[usize]) -> Result<Vec<GivenRow>, String> {
        let cells = self.cells_in(window, sheet)?;
        let (names, rows) = cells.split_first().ok_or("this table is empty")?;
        let is_full = |row: &&Vec<String>| row.iter().any(|cell| !cell.trim().is_empty());
        if wanted.is_empty() {
            return Ok(rows.iter().filter(is_full).map(|row| GivenRow::of_cells(names, row)).collect());
        }
        let row = |number: &usize| {
            let row = number.checked_sub(2).and_then(|at| rows.get(at));
            let row = row.map(|row| GivenRow::of_cells(names, row));
            row.ok_or_else(|| {
                format!("this table has the rows 2 to {}, after the row with the names", cells.len())
            })
        };
        wanted.iter().map(row).collect()
    }

    fn cells_in(&self, window: &str, sheet: &Sheet) -> Result<Vec<Vec<String>>, String> {
        let lines = self.document_of(window, &sheet.path).map_err(|error| error.to_string())?.lines();
        let place = sheet_in(lines, &sheet.sheet).map_err(|error| error.to_string())?;
        let table = Table::of(lines, &place);
        Ok(table.rows().iter().map(|row| table.cells(row)).collect())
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
        let mut found = 0;
        let mut text: Vec<String> = Vec::new();
        if known.is_none() {
            text.push(columns.iter().map(|name| as_copied(name)).collect::<Vec<_>>().join("\t"));
        }
        for row in rows {
            let cell = |name: &String| {
                let value = value_for(row, name, &what.names);
                found += usize::from(value.is_some());
                value.map(|value| as_copied(&words_of(value))).unwrap_or_default()
            };
            text.push(columns.iter().map(cell).collect::<Vec<_>>().join("\t"));
        }
        check_names(&what.names, &columns, rows)?;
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
        let document = self.document_of(&what.to, &sheet.path).map_err(|error| error.to_string())?;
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

fn is_source(node: &UiNode) -> bool {
    sheet_of(node).is_some()
        || matches!(
            node,
            UiNode::List { .. } | UiNode::Table { .. } | UiNode::Checkbox { done_style: true, .. }
        )
}

/// The first table document in a view, or in this widget.
fn sheet_of(view: &UiNode) -> Option<Sheet> {
    all_in(view).into_iter().find_map(|node| match node {
        UiNode::Document { path, sheet, look: DocumentLook::Table, .. } if !path.is_empty() => {
            Some(Sheet { path: path.clone(), sheet: sheet.clone() })
        }
        _ => None,
    })
}

fn all_in(node: &UiNode) -> Vec<&UiNode> {
    let mut all = vec![node];
    node.children().into_iter().for_each(|child| all.extend(all_in(child)));
    all
}

fn names_in(rows: &[GivenRow]) -> Vec<String> {
    rows.first().map(|row| row.values.keys().cloned().collect()).unwrap_or_default()
}

fn words_of(value: &Value) -> String {
    value.as_str().map_or_else(|| value.to_string(), String::from)
}

/// The value for a name at the target: the one that the agent chose, or the one with the same name.
fn value_for<'r>(
    row: &'r GivenRow,
    name: &str,
    names: &BTreeMap<String, String>,
) -> Option<&'r Value> {
    match names.get(name) {
        Some(chosen) => row.values.get(chosen),
        None => row.value(name),
    }
}

/// A name that is nowhere is a mistake, and not an empty value.
fn check_names(
    names: &BTreeMap<String, String>,
    fields: &[String],
    rows: &[GivenRow],
) -> Result<(), String> {
    let columns = names_in(rows);
    let is_known = |(field, column): (&String, &String)| {
        fields.contains(field) && rows.iter().any(|row| row.values.contains_key(column))
    };
    if names.iter().all(is_known) { Ok(()) } else { Err(does_not_fit(&columns, fields)) }
}

fn entry_of(
    row: &GivenRow,
    takes: &Takes,
    names: &BTreeMap<String, String>,
) -> Result<Value, String> {
    check_names(names, &takes.fields, std::slice::from_ref(row))?;
    if names.is_empty() {
        let columns: Vec<String> = row.values.keys().cloned().collect();
        return row.entry(&takes.fields).ok_or_else(|| does_not_fit(&columns, &takes.fields));
    }
    let value = |name: &String| Some((name.clone(), value_for(row, name, names)?.clone()));
    Ok(Value::Object(takes.fields.iter().filter_map(value).collect::<Values>()))
}

fn does_not_fit(columns: &[String], fields: &[String]) -> String {
    format!(
        "the names don't fit. The rows have: {}. The target has: {}. Say in `names` which name of the target \
         gets which name of the rows, copied exactly, such as {{ \"amount\": \"Total\" }}. What needs more \
         than that goes with `send_message`",
        columns.join(", "),
        fields.join(", ")
    )
}
