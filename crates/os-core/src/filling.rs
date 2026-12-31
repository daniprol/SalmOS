//! Filling the rest of a column from a few examples: which cells, and what a model answers. The answer has only the new
//! cells and the number of their row, so 300 rows take seconds, and no other cell can change.

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Which cells of a table somebody wants filled.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Fill {
    /// The id of the widget that shows the table.
    pub id: String,
    /// The whole path of the file.
    pub path: String,
    /// Such as `D2:D11`, with the sheet before it in a book.
    pub at: String,
    /// The examples in `at`, after dragging the corner of a selection. All others in `at` get something new then. Without
    /// it, only empty cells get something, and what stands in the same columns are the examples.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<String>,
}

/// An answer to [`crate::Quick::Fill`].
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Cells {
    pub cells: Vec<FilledRow>,
    /// What the person should know about all of it. Can be empty.
    #[serde(default)]
    pub note: String,
    /// Why this can't be done from what is in the table. Then there are no cells, and an agent with tools does it.
    #[serde(default)]
    pub cant: String,
}

/// The new cells of one row.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct FilledRow {
    /// From 1, as people count them.
    pub row: usize,
    /// One for each column. An empty one stays as it is.
    pub text: Vec<String>,
    /// Why the person should look at it. Empty when it is clear.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub unsure: String,
}

impl Cells {
    /// Reads the answer of a model. The error says what is wrong with it, in words for the model.
    pub fn read(answer: &Value) -> Result<Self, String> {
        let cells = Cells::deserialize(answer).map_err(|it| it.to_string())?;
        if cells.cells.is_empty() && cells.cant.trim().is_empty() {
            return Err("it needs `cells`, or the reason in `cant`".into());
        }
        Ok(cells)
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn an_answer_has_cells_or_a_reason() {
        let read = |answer| Cells::read(&answer);
        let cells = read(json!({ "cells": [{ "row": 5, "text": ["Food"] }] })).unwrap();
        assert_eq!((cells.cells[0].row, cells.cells[0].text[0].as_str()), (5, "Food"));
        assert!(read(json!({ "cells": [], "cant": "it is on a web page" })).is_ok());
        assert!(read(json!({ "cells": [], "note": "Done" })).unwrap_err().contains("`cant`"));
        assert!(read(json!({ "cells": [{ "row": -1, "text": [] }] })).is_err());
        assert!(read(json!({ "lines": [] })).is_err());
    }
}
