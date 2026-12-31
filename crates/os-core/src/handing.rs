//! What goes from one window to another when a person drags or copies it there, or an agent hands it over: rows of a
//! list or a table, tasks, letters.
//!
//! No app has to know the other one. What a row has is read from the view: the headers of a table are the names of its
//! values. An app can say it better in `gives`. What a window does with rows is in [`Takes`], with `entries`: the app gets
//! one message for each of them. [`fit`] decides whether the names say enough for that, or whether a model has to look at
//! it. The screen asks it for the words to show, and the engine asks it again when the person lets go.

mod cells;

use serde::de::Error;
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{Map, Value, json};

use crate::language::{tr, tr_with};
use crate::taking::{Takes, Target};
use crate::ui::{Desktop, TextStyle, UiNode};
pub use cells::{as_text, rows_in_table, rows_in_text};

/// What a row has, by the names of its columns or fields.
pub type Values = Map<String, Value>;

/// The name in `gives` for how the row reads in one line.
const LINE: &str = "text";

/// One row on its way.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct GivenRow {
    /// All of it in one line, for an app that only wants a text.
    pub line: String,
    pub values: Values,
}

impl GivenRow {
    fn new(line: String, values: Values) -> Self {
        let said = values.get(LINE).and_then(Value::as_str).filter(|it| !it.is_empty());
        GivenRow { line: said.map_or(line, String::from), values }
    }

    /// The cells of a table with the names of its columns.
    pub fn of_cells(names: &[String], cells: &[String]) -> Self {
        let name = |column: usize| match names.get(column).map(|name| name.trim()) {
            None | Some("") => tr_with("Column {number}", &[("number", &(column + 1))]),
            Some(name) => name.to_string(),
        };
        let values = cells.iter().enumerate().map(|(at, cell)| (name(at), json!(cell)));
        let full: Vec<&str> =
            cells.iter().map(|it| it.trim()).filter(|it| !it.is_empty()).collect();
        GivenRow { line: full.join(", "), values: values.collect() }
    }

    /// The value with this name, also when one is written `Due date` and the other `due_date`.
    pub fn value(&self, name: &str) -> Option<&Value> {
        self.values.iter().find(|(known, _)| is_same_name(known, name)).map(|(_, value)| value)
    }

    /// What the message for an entry has. `None` when the names of the row don't fit.
    pub fn entry(&self, fields: &[String]) -> Option<Value> {
        let names: Vec<String> = self.values.keys().cloned().collect();
        match fit(&names, fields) {
            Fit::AsText => Some(json!({ &fields[0]: self.line })),
            Fit::ByName { .. } => {
                let value = |field: &String| Some((field.clone(), self.value(field)?.clone()));
                Some(Value::Object(fields.iter().filter_map(value).collect()))
            }
            Fit::WithModel => None,
        }
    }
}

/// An empty table in Lua could also be a list.
pub(crate) fn given<'de, D: Deserializer<'de>>(from: D) -> Result<Values, D::Error> {
    named(Value::deserialize(from)?).map_err(D::Error::custom)
}

pub(crate) fn all_given<'de, D: Deserializer<'de>>(from: D) -> Result<Vec<Values>, D::Error> {
    let all = Vec::<Value>::deserialize(from)?;
    all.into_iter().map(named).collect::<Result<_, _>>().map_err(D::Error::custom)
}

fn named(value: Value) -> Result<Values, &'static str> {
    match value {
        Value::Object(values) => Ok(values),
        Value::Array(empty) if empty.is_empty() => Ok(Values::new()),
        _ => Err("`gives` needs a table of named values for each row"),
    }
}

/// The rows of a widget that can go somewhere else. `None` for a widget that has none. A task is the only row of itself.
pub fn rows_given(node: &UiNode, rows: &[usize]) -> Option<Vec<GivenRow>> {
    let said = |all: &[Values], at: usize| all.get(at).filter(|it| !it.is_empty()).cloned();
    let row = |at: usize| -> Option<GivenRow> {
        match node {
            UiNode::List { items, gives, .. } => {
                let text = items.get(at)?;
                let plain = || Map::from_iter([(LINE.to_string(), json!(text))]);
                Some(GivenRow::new(text.clone(), said(gives, at).unwrap_or_else(plain)))
            }
            UiNode::Table { headers, rows, gives, .. } => {
                let row = GivenRow::of_cells(headers, rows.get(at)?);
                match said(gives, at) {
                    Some(values) => Some(GivenRow::new(row.line, values)),
                    None => Some(row),
                }
            }
            UiNode::Feed { rows, first, .. } => {
                let row = rows.get(at.checked_sub(*first)?)?;
                let cells = [&row.title, &row.line, &row.note].map(String::clone);
                let names = [tr("Title"), tr("Text"), tr("Date")].map(String::from);
                let plain = GivenRow::of_cells(&names, &cells);
                if row.gives.is_empty() {
                    return Some(plain);
                }
                Some(GivenRow::new(plain.line, row.gives.clone()))
            }
            UiNode::Row { gives, .. } if !gives.is_empty() => {
                Some(GivenRow::new(words_in(node, gives).join(", "), gives.clone()))
            }
            UiNode::Checkbox { label, checked, done_style: true, .. } => {
                let values = [(LINE.to_string(), json!(label)), ("done".into(), json!(checked))];
                Some(GivenRow { line: label.clone(), values: Map::from_iter(values) })
            }
            _ => None,
        }
    };
    let rows: Vec<GivenRow> = rows.iter().filter_map(|at| row(*at)).collect();
    (!rows.is_empty()).then_some(rows)
}

/// What a person reads in a `Row`, without what only says how things stand: its labels, and boxes such as `Returned`
/// whose words are none of the values.
fn words_in(row: &UiNode, gives: &Values) -> Vec<String> {
    match row {
        UiNode::Text { content, style, .. } if *style != TextStyle::Badge => {
            Some(content.trim()).filter(|it| !it.is_empty()).map(String::from).into_iter().collect()
        }
        UiNode::Checkbox { label, .. } if gives.values().any(|it| it == label) => {
            vec![label.clone()]
        }
        _ => row.children().into_iter().flat_map(|it| words_in(it, gives)).collect(),
    }
}

/// How the names of a row fit the fields of a message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Fit {
    /// The message has one field, and gets the whole row as a text.
    AsText,
    /// Each field has its value. The other values of the row stay behind.
    ByName { left_out: Vec<String> },
    /// Somebody has to understand what the names mean.
    WithModel,
}

/// Plain code decides, and nothing is guessed: a wrong value in the right place is worse than a question.
pub fn fit(names: &[String], fields: &[String]) -> Fit {
    match fields {
        [] => Fit::WithModel,
        [_] => Fit::AsText,
        _ if fields.iter().all(|field| names.iter().any(|name| is_same_name(name, field))) => {
            let is_left = |name: &&String| !fields.iter().any(|field| is_same_name(name, field));
            Fit::ByName { left_out: names.iter().filter(is_left).cloned().collect() }
        }
        _ => Fit::WithModel,
    }
}

/// Whether two names mean the same: `Due date` is `due_date`.
pub fn is_same_name(name: &str, field: &str) -> bool {
    let plain = |text: &str| {
        let letters = text.chars().filter(|letter| letter.is_alphanumeric());
        letters.flat_map(char::to_lowercase).collect::<String>()
    };
    let (one, other) = (plain(name), plain(field));
    // Signs such as `%` have no letters.
    if one.is_empty() { name.trim() == field.trim() } else { one == other }
}

/// What the screen knows of rows that the person holds.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct HeldRows {
    /// The window that they are from.
    pub window: String,
    pub names: Vec<String>,
    pub count: usize,
}

impl HeldRows {
    pub fn new(window: &str, rows: &[GivenRow]) -> Self {
        let names = rows.iter().flat_map(|row| row.values.keys());
        let mut all: Vec<String> = Vec::new();
        names.for_each(|name| {
            if !all.contains(name) {
                all.push(name.clone());
            }
        });
        HeldRows { window: window.into(), names: all, count: rows.len() }
    }
}

/// What happens with rows where the person holds them.
#[derive(Debug, Clone, PartialEq)]
pub enum RowsGo {
    /// The window gets a message for each. `title` is that of the window.
    In {
        takes: Takes,
        title: String,
        fit: Fit,
    },
    /// They go along with a question to the agent.
    Asked,
    /// Only a model could say what goes where, and there is none.
    NeedsAgent {
        title: String,
    },
    Nowhere,
}

pub fn where_rows_go(target: &Target, desktop: &Desktop, rows: &HeldRows) -> RowsGo {
    let id = match target {
        Target::Agent => return RowsGo::Asked,
        Target::Window(id) if *id != rows.window => id,
        _ => return RowsGo::Nowhere,
    };
    let window = desktop.windows.iter().find(|window| window.id() == Some(id));
    let Some(UiNode::Window { takes, title, .. }) = window else { return RowsGo::Nowhere };
    let Some(takes) = takes.iter().find(|takes| takes.entries) else { return RowsGo::Nowhere };
    let (takes, title) = (takes.clone(), title.clone());
    match fit(&rows.names, &takes.fields) {
        Fit::WithModel if !desktop.agent.connected => RowsGo::NeedsAgent { title },
        fit => RowsGo::In { takes, title, fit },
    }
}

impl RowsGo {
    /// The two lines beside the mouse. The second one is always the words of SalmOS, which name the window, because the
    /// first one can be from whoever wrote the app.
    pub fn words(&self, count: usize) -> [String; 2] {
        let rows = how_many(count);
        match self {
            RowsGo::In { takes, title, fit } => {
                let (label, count) = if takes.label.is_empty() {
                    (tr_with("Add {rows}", &[("rows", &rows)]), String::new())
                } else {
                    (takes.label.clone(), format!("{rows} · "))
                };
                let more = match fit {
                    Fit::WithModel => format!(" · {}", tr("with AI")),
                    Fit::ByName { left_out } if !left_out.is_empty() => {
                        format!(
                            " · {}",
                            tr_with("without {names}", &[("names", &left_out.join(", "))])
                        )
                    }
                    _ => String::new(),
                };
                [label, format!("{count}{title}{more}")]
            }
            RowsGo::Asked => [tr_with("Ask about {files}", &[("files", &rows)]), String::new()],
            RowsGo::NeedsAgent { title } => [
                tr("This needs an agent, to see what goes where").into(),
                format!("{rows} · {title}"),
            ],
            RowsGo::Nowhere => [rows, String::new()],
        }
    }
}

pub fn how_many(count: usize) -> String {
    match count {
        1 => tr("1 entry").into(),
        _ => tr_with("{count} entries", &[("count", &count)]),
    }
}

#[cfg(test)]
mod tests;
