//! What a file or a piece of code was, and what it becomes.

use serde::{Deserialize, Serialize};

/// One line of a comparison.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiffLine {
    pub kind: DiffKind,
    #[serde(default)]
    pub text: String,
    /// Where the line is in its file, from 1. For a removed line that is the old file, for all
    /// others the new one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub number: Option<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DiffKind {
    /// In both, shown so that one can see where the change is.
    Same,
    Added,
    Removed,
    /// Lines without a change that are left out. The text says how many, such as `12 lines`.
    Skipped,
    /// A new file starts here. The text is its path.
    File,
}
