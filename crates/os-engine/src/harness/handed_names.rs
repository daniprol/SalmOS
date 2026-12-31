//! Which name of the rows goes to which name of the target, as an agent says it in the tool `hand_over`.
//!
//! What it means is clear also with other capital letters, and when it says all pairs the other way round. SalmOS doesn't
//! ask again for that. A name that is nowhere is a mistake, and the answer lists all of them.

use std::collections::BTreeMap;

use os_core::{GivenRow, Values, is_same_name};
use serde_json::Value;

type Names = BTreeMap<String, String>;

/// Only the rows with one of these values in each column. A model counts rows wrong, and this is right for a thousand.
pub(super) fn only_these(
    rows: Vec<GivenRow>,
    only: &BTreeMap<String, Vec<String>>,
) -> Result<Vec<GivenRow>, String> {
    if let Some(missing) =
        only.keys().find(|name| !rows.iter().any(|row| row.value(name).is_some()))
    {
        let names = names_in(&rows).join(", ");
        return Err(format!("the rows have no `{missing}` for `where`. They have: {names}"));
    }
    let is_wanted = |row: &GivenRow| {
        only.iter().all(|(name, values)| {
            let value = row.value(name).map(words_of).unwrap_or_default();
            values.iter().any(|it| it.trim().eq_ignore_ascii_case(value.trim()))
        })
    };
    let wanted: Vec<GivenRow> = rows.iter().filter(|row| is_wanted(row)).cloned().collect();
    if wanted.is_empty() {
        let there = only.keys().map(|name| {
            let mut values: Vec<String> =
                rows.iter().filter_map(|row| row.value(name)).map(words_of).collect();
            values.sort();
            values.dedup();
            values.truncate(12);
            format!("`{name}` has: {}", serde_json::json!(values))
        });
        return Err(format!("no row fits `where`. {}", there.collect::<Vec<_>>().join(". ")));
    }
    Ok(wanted)
}

/// What the message for each row has.
pub(super) fn entries_of(
    rows: &[GivenRow],
    fields: &[String],
    names: &Names,
) -> Result<Vec<Value>, String> {
    let names = clean_names(names, fields, rows)?;
    let entry = |row: &GivenRow| {
        if names.is_empty() {
            return row.entry(fields).ok_or_else(|| does_not_fit(&names_in(rows), fields));
        }
        let value = |name: &String| Some((name.clone(), value_for(row, name, &names)?.clone()));
        Ok(Value::Object(fields.iter().filter_map(value).collect::<Values>()))
    };
    rows.iter().map(entry).collect()
}

/// The names as both sides write them. One that is nowhere is a mistake, and not an empty value.
pub(super) fn clean_names(
    names: &Names,
    fields: &[String],
    rows: &[GivenRow],
) -> Result<Names, String> {
    let columns = names_in(rows);
    let find = |all: &[String], name: &str| {
        let exact = all.iter().find(|it| *it == name);
        exact.or_else(|| all.iter().find(|it| is_same_name(it, name))).cloned()
    };
    let as_said =
        |(field, column): (&String, &String)| Some((find(fields, field)?, find(&columns, column)?));
    let turned =
        |(column, field): (&String, &String)| Some((find(fields, field)?, find(&columns, column)?));
    let clean = names.iter().map(as_said).collect::<Option<Names>>();
    let clean = clean.or_else(|| names.iter().map(turned).collect());
    clean.ok_or_else(|| does_not_fit(&columns, fields))
}

/// The value for a name at the target: the one that the agent chose, or the one with the same name.
pub(super) fn value_for<'r>(row: &'r GivenRow, name: &str, names: &Names) -> Option<&'r Value> {
    match names.get(name) {
        Some(chosen) => row.values.get(chosen),
        None => row.value(name),
    }
}

pub(super) fn names_in(rows: &[GivenRow]) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for name in rows.iter().flat_map(|row| row.values.keys()) {
        if !names.contains(name) {
            names.push(name.clone());
        }
    }
    names
}

pub(super) fn words_of(value: &Value) -> String {
    value.as_str().map_or_else(|| value.to_string(), String::from)
}

pub(super) fn does_not_fit(columns: &[String], fields: &[String]) -> String {
    format!(
        "the names don't fit. The rows have: {}. The target has: {}. Say in `names` which name of the target \
         gets which name of the rows, such as {{ \"amount\": \"Total\" }}. What needs more than that goes with \
         `send_message`",
        columns.join(", "),
        fields.join(", ")
    )
}
