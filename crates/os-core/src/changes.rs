//! Changes as plain data: what the person did by hand, and what a model wants to change in the same window. SalmOS
//! checks each change and makes all of them as one step, through the same gate as everything else.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::idea::read_payload;

/// Something that the person changed by hand lately, in a window or in the file that it shows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct JustDid {
    /// Where, such as `choir.csv, line 2` or `tasks[3].text`.
    pub at: String,
    /// What was there before. Empty when it is new.
    pub before: String,
    /// What is there now. Empty when it is gone.
    pub after: String,
}

/// An answer to a [`crate::Quick`] question. It names places and values and never has code.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Changes {
    /// For the file that the window shows.
    pub lines: Vec<LineChange>,
    /// For any other app, in their order.
    pub entries: Vec<Entry>,
    /// What the person should know, such as what was left out. Can be empty.
    pub note: String,
    /// Why this needs more than changes. Then there are none, and an agent with tools does it.
    pub cant: String,
}

/// One line that gets another text, or several, or goes away.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct LineChange {
    /// From 1, as it was before all of the changes. 0 for new lines at the end.
    pub line: usize,
    /// The text that is there, so that no change gets into the wrong line. Empty for new lines at the end.
    pub old: String,
    /// The lines in its place. None when it goes away.
    pub new: Vec<String>,
    /// Why the person should look at it. Empty when it is clear.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub unsure: String,
}

/// A message to an app, one of those that it understands.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Entry {
    pub msg_type: String,
    pub payload: Value,
    /// Why the person should look at it. Empty when it is clear.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub unsure: String,
}

impl Changes {
    /// Reads the answer of a model. An error says what is wrong with it, in words for the model. One bad change
    /// spoils all, because a list with a hole looks as if it was complete.
    pub fn read(answer: &Value) -> Result<Self, String> {
        let mut changes: Changes = Changes::deserialize(answer).map_err(|it| it.to_string())?;
        for entry in &mut changes.entries {
            if entry.msg_type.trim().is_empty() {
                return Err("each of `entries` needs `msg_type`".into());
            }
            entry.payload = read_payload(&entry.payload)?;
        }
        if changes.is_empty() && changes.cant.trim().is_empty() {
            return Err("it needs `lines` or `entries`, or the reason in `cant`".into());
        }
        Ok(changes)
    }

    pub fn is_empty(&self) -> bool {
        self.lines.is_empty() && self.entries.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn an_answer_has_changes_or_a_reason() {
        let line = json!({ "line": 3, "old": "a", "new": ["b", "c"], "unsure": "" });
        let entry = json!({ "msg_type": "add", "payload": "{\"value\": \"Milk\"}", "unsure": "?" });
        let read = Changes::read(&json!({ "lines": [line], "entries": [entry] })).unwrap();
        assert_eq!((read.lines[0].line, read.lines[0].new.len()), (3, 2));
        assert_eq!(read.entries[0].payload, json!({ "value": "Milk" }));
        assert!(Changes::read(&json!({ "cant": "it needs a web page" })).unwrap().is_empty());
        assert!(Changes::read(&json!({ "note": "Done" })).unwrap_err().contains("`cant`"));
    }

    #[test]
    fn one_bad_change_spoils_all() {
        let good = json!({ "msg_type": "add", "payload": {} });
        for bad in [json!({ "payload": {} }), json!({ "msg_type": "add", "payload": "[1]" })] {
            assert!(Changes::read(&json!({ "entries": [good, bad] })).is_err());
        }
        assert!(Changes::read(&json!({ "lines": [{ "line": -1, "old": "a" }] })).is_err());
    }
}
