//! What SalmOS and an app that is a WebAssembly program say to each other.
//!
//! Such an app is a normal program, in any language that has the target WASI. For each call, SalmOS starts
//! it, writes one [`ProgramCall`] as JSON to its standard input, and reads the answer as JSON from its
//! standard output:
//!
//! | `ask.call` | Answer |
//! | :-- | :-- |
//! | `start` | [`ProgramStart`]: what the app is, and the model of a new window |
//! | `update` | [`ProgramUpdate`]: the new model, and what the OS should do |
//! | `view` | a [`crate::UiNode::Window`] |
//! | `compute` | whatever the app wants to know, see [`Command::Compute`]. Only here it can read files |
//!
//! Nothing stays between two calls, so everything that the app has to know is in its model. A program that
//! ends with an error code has a mistake, and what it wrote to its standard error says which one.

use std::fs::File;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::app::MessageFields;
use crate::error::OsError;
use crate::event::{Command, Message};
use crate::language::Language;
use crate::package::May;
use crate::ui::IconName;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProgramCall<Model = Value> {
    pub ask: ProgramAsk<Model>,
    #[serde(flatten)]
    pub around: Around,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "call", rename_all = "snake_case")]
pub enum ProgramAsk<Model = Value> {
    Start,
    Update { model: Model, message: Message },
    View { model: Model },
    Compute { input: Value },
}

/// Runs a program for a [`Command::Compute`], on any thread.
pub type Computer = Arc<dyn Fn(Job) -> Result<Value, OsError> + Send + Sync>;

/// What a program gets for a [`Command::Compute`].
#[derive(Debug, Default)]
pub struct Job {
    pub input: Value,
    /// Each with the name that the program knows it by. It can only read them.
    pub files: Vec<(String, File)>,
    /// Becomes true when nobody waits for the answer any more.
    pub is_over: Arc<AtomicBool>,
}

/// What a program can't find out by itself.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct Around {
    /// Milliseconds since 1970.
    pub now_ms: u64,
    /// How many minutes the clock on the wall is ahead of UTC.
    pub utc_offset: i32,
    /// The language of the person.
    pub language: Language,
}

/// What an app is. Everything but the title and the model can be left out.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct ProgramStart<Model = Value> {
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<IconName>,
    /// All that it may ever do.
    #[serde(default, skip_serializing_if = "May::is_nothing")]
    pub may: May,
    /// Messages that it understands but no widget sends.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub messages: Vec<String>,
    /// See [`crate::App::message_fields`].
    #[serde(default, skip_serializing_if = "MessageFields::is_empty")]
    pub fields: MessageFields,
    /// See [`crate::App::remembers`].
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub remember: Vec<String>,
    pub model: Model,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProgramUpdate<Model = Value> {
    pub model: Model,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub commands: Vec<Command>,
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_call_is_short_and_flat() {
        let ask = ProgramAsk::View { model: json!({ "count": 1 }) };
        let call = ProgramCall { ask, around: Around::default() };
        let text = json!({
            "ask": { "call": "view", "model": { "count": 1 } },
            "now_ms": 0, "utc_offset": 0, "language": "en",
        });
        assert_eq!(json!(call), text);
        assert_eq!(serde_json::from_value::<ProgramCall>(text).unwrap(), call);
    }

    #[test]
    fn a_title_and_a_model_are_enough() {
        let start = json!({ "title": "Clock", "model": {} });
        let read: ProgramStart = serde_json::from_value(start.clone()).unwrap();
        assert_eq!(json!(read), start);
        let update: ProgramUpdate = serde_json::from_value(json!({ "model": {} })).unwrap();
        assert!(update.commands.is_empty());
        let wrong = json!({ "title": "Clock", "model": {}, "may": ["root"] });
        assert!(serde_json::from_value::<ProgramStart>(wrong).is_err());
    }
}
