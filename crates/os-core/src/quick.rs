//! The quick question: one question to a model without any tool. Its answer has one of a few forms, SalmOS checks it
//! against that form, and nobody has to trust a free text. It takes seconds where an agent with tools takes half a
//! minute, and nothing that stands in the data can make it do something else.
//!
//! This is the only way to ask a model something small. Whoever needs one adds a [`Quick`], its instructions in
//! `os-engine/src/harness/`, and maybe a form. Costs, limits, errors and the choice of the model are the same for all.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::changes::Changes;
use crate::error::OsError;
use crate::idea::Idea;

/// What the question is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Quick {
    /// The person waits for a few ideas for a window, or for what they selected in it.
    Window,
    /// The next step for a new letter in the mailbox. A small model is enough for that.
    Letter,
    /// The person did the first few by hand, and wants the rest done in the same way.
    GoOn,
    /// What is in a file or in some rows, as entries for a window. The pages of a scan come as pictures.
    Entries,
}

/// What an answer has to be.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Form {
    /// See [`Idea::read_all`].
    Ideas,
    /// See [`Changes::read`].
    Changes,
}

/// In JSON, ideas are a list and changes are an object.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum QuickAnswer {
    /// Best first. Nothing at all is a good answer too.
    Ideas(Vec<Idea>),
    Changes(Changes),
}

impl Quick {
    pub fn form(self) -> Form {
        match self {
            Quick::Window | Quick::Letter => Form::Ideas,
            Quick::GoOn | Quick::Entries => Form::Changes,
        }
    }

    /// Reads the answer of a model. The error says what is wrong with it, in words for the model.
    pub fn read(self, answer: &Value) -> Result<QuickAnswer, String> {
        match self.form() {
            Form::Ideas => Idea::read_all(answer).map(QuickAnswer::Ideas),
            Form::Changes => Changes::read(answer).map(QuickAnswer::Changes),
        }
    }
}

impl QuickAnswer {
    /// The ideas in it. A brain that answers something else has none.
    pub fn ideas(self) -> Vec<Idea> {
        match self {
            QuickAnswer::Ideas(ideas) => ideas,
            QuickAnswer::Changes(_) => Vec::new(),
        }
    }

    pub fn changes(self) -> Result<Changes, OsError> {
        match self {
            QuickAnswer::Changes(changes) => Ok(changes),
            QuickAnswer::Ideas(_) => Err(OsError::Brain("it has no changes".into())),
        }
    }
}
