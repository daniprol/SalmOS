//! What the person's own agent found in the code of an app that somebody else made.
//!
//! It is advice and never a permission. The code can try to trick its reader, so a [`Review`] says what is there and
//! where, and leaves the verdict to the person. It stays on their computer.

use serde::{Deserialize, Serialize};

use crate::package::PackageSource;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Review {
    pub id: String,
    /// What the app is called, and which version it is. Both are the words of its author.
    pub name: String,
    pub version: String,
    /// `None` for an app that never was a package.
    pub source: Option<PackageSource>,
    /// Which code it is about, and what that wanted to do: a SHA-256. Other code needs another review.
    pub code: String,
    pub at_ms: u64,
    /// The name of the model.
    pub by: String,
    /// The version of the review that it went on from. Empty when it read everything for the first time.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub since: String,
    pub state: ReviewState,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "is", rename_all = "snake_case")]
pub enum ReviewState {
    /// `run` is what `os.cancel` takes.
    Working {
        run: String,
    },
    Failed {
        problem: String,
    },
    Done {
        /// What the app does.
        does: String,
        /// Whether that needs what the app asks for.
        fits: String,
        /// What a person should look at. Often there is nothing.
        odd: Vec<Odd>,
    },
}

/// A place in the code that is not what somebody would expect in such an app.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Odd {
    pub what: String,
    /// The number of the first line, from 1.
    pub line: usize,
    /// These lines as they are in the code. SalmOS puts them here, so no model can make them up.
    pub code: Vec<String>,
}

impl Review {
    pub fn is_done(&self) -> bool {
        matches!(self.state, ReviewState::Done { .. })
    }

    pub fn is_working(&self) -> bool {
        matches!(self.state, ReviewState::Working { .. })
    }
}
