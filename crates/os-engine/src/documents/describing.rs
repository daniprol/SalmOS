//! What an agent learns about the documents of a window, beside its widgets: how long they are, where the
//! person is, and what they have selected. The text itself is a file, which the agent can read in parts.

use os_core::{Actor, DocumentLook};
use serde_json::{Map, Value, json};

use super::plain;
use crate::runtime::Runtime;

/// How much of what is selected an agent sees, in letters.
const MOST_SELECTED: usize = 2000;
/// How many results of formulas an agent sees.
const MOST_RESULTS: usize = 60;
/// How many comments.
const MOST_COMMENTS: usize = 40;
/// And how many words that are spelled wrong.
const MOST_WRONG: usize = 60;

impl Runtime {
    /// Adds to the widgets of a window, as an agent reads them, what it wants to know about its documents.
    pub(crate) fn describe_documents(&self, window_id: &str, widgets: &mut Value) {
        match widgets {
            Value::Array(all) => {
                for widget in all {
                    self.describe_documents(window_id, widget);
                }
            }
            Value::Object(fields) if fields.get("type").is_some_and(|it| it == "document") => {
                self.describe_document(window_id, fields);
            }
            Value::Object(fields) => {
                for field in fields.values_mut() {
                    self.describe_documents(window_id, field);
                }
            }
            _ => {}
        }
    }

    /// Adds to the fields of one document widget what an agent wants to know about it.
    fn describe_document(&self, window_id: &str, fields: &mut Map<String, Value>) {
        let text = |name: &str| fields.get(name).and_then(Value::as_str).unwrap_or_default();
        let path = plain(&self.whole_path(window_id, text("path")));
        let sheet = text("sheet").to_string();
        let look = self.documents.look_in_widget(window_id, text("id"), &Actor::Human);
        let selection = look.map(|look| look.selection).unwrap_or_default();
        if !self.documents.may_use(window_id, &path) {
            return;
        }
        let Some(document) = self.documents.loaded.get(&path) else { return };
        fields.insert("path".into(), json!(path));
        fields.insert("line_count".into(), json!(document.lines().len()));
        fields.insert("caret_line".into(), json!(selection.to.line + 1));
        let is_table = fields.get("look").is_some_and(|look| look == "table");
        let look = if is_table { DocumentLook::Table } else { DocumentLook::Code };
        let selected = document.selected(&sheet, selection, look).unwrap_or_default();
        if is_table {
            let cells = document.about_selected(&sheet, selection)["cells"].clone();
            fields.insert("cells".into(), cells);
            fields.insert("results".into(), document.results_by_name(&sheet, MOST_RESULTS));
        }
        if let Some(cells) = document.cells_on_page(selection) {
            fields.insert("cells".into(), json!(cells));
        }
        let mut comments = document.list_comments(MOST_COMMENTS);
        for comment in comments.iter_mut().filter_map(Value::as_object_mut) {
            let line = comment.get("line").and_then(Value::as_u64).unwrap_or_default();
            comment.insert("line".into(), json!(line + 1));
            comment.remove("selection");
        }
        if !comments.is_empty() {
            fields.insert("comments".into(), json!(comments));
        }
        let language = fields.get("spelling").cloned();
        let language = language.and_then(|it| serde_json::from_value(it).ok());
        if let Some(language) = language {
            let mut wrong = self.wrong_words(document, language);
            wrong.truncate(MOST_WRONG);
            fields.insert("spelled_wrong".into(), json!(wrong));
        }
        if !selected.is_empty() {
            let selected = crate::harness::cut(&selected, MOST_SELECTED);
            fields.insert("selected".into(), selected.into());
        }
    }
}
