//! What an agent did in a window, marked where it did it: the same for the rows of an app, the cells of a sheet and
//! the lines of a letter. No app knows about it.
//!
//! The OS finds the marks by itself, from before and after the work of an agent. Nobody has to believe what a model
//! says about its own work. What a model can add is a [`Remark`], and so can plain code that checks what was written.
//!
//! Marks are only for the eye. They are in no history and no file. The quiet ones go away when the person types on. Those
//! with a doubt stay until the person changed that place or said that it is right.

use serde::{Deserialize, Serialize};

/// All marks in one window.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct WindowMarks {
    /// What the title says about them, such as `3 new` and `2 to look at`.
    pub words: Vec<String>,
    /// In reading order.
    pub marks: Vec<AgentMark>,
}

/// One thing that an agent did.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AgentMark {
    /// For the messages `os.put_back` and `os.is_right`.
    pub id: u64,
    pub place: MarkPlace,
    pub kind: MarkKind,
    /// Why the person should look at it, in a sentence. It stands out then.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub doubt: Option<String>,
    /// Where it is from.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<MarkSource>,
    /// Whether the person can put back only this. What somebody else changed again since then stays.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub can_put_back: bool,
}

/// Where a mark is in a window.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct MarkPlace {
    /// The way to the widget, as positions in [`crate::UiNode::children`].
    pub path: Vec<usize>,
    /// The first row of a list or a table, or the first line of a document, and how many there are. `None` for the whole
    /// widget. A document counts its lines as [`crate::Seen`] does. With no rows, something is gone before that row.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rows: Option<(usize, usize)>,
    /// Only a part of a single row: from which letter to before which one, or the same with columns in a table. When both
    /// are the same, something is gone there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub part: Option<(usize, usize)>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum MarkKind {
    New,
    /// With the text that was there before.
    Changed {
        old: String,
    },
    /// The agent changed nothing here, and says something about it.
    Note {
        words: String,
    },
    /// Nothing is there any more, and nobody would notice. This was there.
    Gone {
        old: String,
    },
}

/// The place in a file that something is from.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct MarkSource {
    /// In the workspace.
    pub path: String,
    /// From 1, in a file with pages.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page: Option<usize>,
    /// The words in the file, such as `Transferencia a ES92 4402`. They are foreign text.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub words: String,
}

/// What somebody who writes for an agent says about a place in a window, such as a model that isn't sure or plain code that
/// checks what was written. It becomes a mark, or a part of the one that is there.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Remark {
    /// A text in the window, such as `2026-08-06`. The remark goes to where it is.
    pub value: String,
    /// Other values of the same row or entry, because the same text can be in several.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub beside: Vec<String>,
    /// For the person, in a sentence. Empty when there is only a source.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub words: String,
    /// The person should look at it. Otherwise it is only a note.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub is_doubt: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<MarkSource>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mark_is_short_when_it_is_sent() {
        let mark = AgentMark {
            id: 1,
            place: MarkPlace { path: vec![0, 2], rows: Some((6, 1)), part: None },
            kind: MarkKind::New,
            doubt: None,
            source: None,
            can_put_back: false,
        };
        let text = serde_json::to_string(&mark).unwrap();
        assert_eq!(text, r#"{"id":1,"place":{"path":[0,2],"rows":[6,1]},"kind":{"kind":"new"}}"#);
        assert_eq!(serde_json::from_str::<AgentMark>(&text).unwrap(), mark);
    }
}
