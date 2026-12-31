//! A copy of the person's files that an agent works on, until the person keeps or discards what it
//! changed. For people it is always "a copy". The code says branch, because so much else is a copy.

use serde::{Deserialize, Serialize};

use crate::diff::DiffLine;
use crate::foreign::Source;

/// What the person can know about a branch without looking into it. The files that changed come with
/// [`crate::Command::ReadBranch`].
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Branch {
    /// Safe as the name of a file, such as `copy-3`.
    pub id: String,
    /// The id of the [`crate::Conversation`]. While the branch waits, its next requests go on in it.
    pub conversation: String,
    /// The words of the person that it began with.
    pub request: String,
    /// The latest run that worked on it.
    pub run: String,
    /// Which of several attempts at the same request it is, and `None` when it is the only one.
    pub attempt: Option<Attempt>,
    pub state: BranchState,
    /// What is different from the person's files, as it was when the agent ended.
    pub changed: BranchChanges,
    /// How many of those files the person kept.
    pub kept: Option<usize>,
    /// Files that were not copied, because they are private or very large.
    pub left_out: Vec<String>,
    /// What its agents read that is not from the person.
    pub foreign: Vec<Source>,
    /// When it began.
    pub at_ms: u64,
    /// When the person decided about it.
    pub decided_ms: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Attempt {
    /// The run that started all of them.
    pub of: String,
    /// From 1.
    pub number: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BranchState {
    /// An agent works on it, or the files are still being copied or compared.
    #[default]
    Working,
    /// It waits for the decision of the person.
    Ready,
    Kept,
    /// It can still come back for some days.
    Discarded,
}

/// How much is different, in numbers.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct BranchChanges {
    pub changed: usize,
    pub added: usize,
    pub removed: usize,
    /// How many of them the person changed too, since the copy was made.
    pub conflicts: usize,
    pub lines_added: usize,
    pub lines_removed: usize,
}

impl BranchChanges {
    pub fn files(&self) -> usize {
        self.changed + self.added + self.removed
    }
}

/// A file that is different in a branch, compared with the person's file of now.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BranchFile {
    /// Also a folder that nobody reads file by file, such as `node_modules`, or one with very many files.
    pub path: String,
    pub change: BranchChange,
    /// The path that it had before, when it only got another one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub was: Option<String>,
    /// How many files it stands for: more than one for such a folder, and 0 for a folder without files.
    pub files: usize,
    /// It stands for what changed in this folder. Then `lines` has the names, if there are any.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub is_folder: bool,
    /// The person changed it too, since the copy was made.
    #[serde(default)]
    pub is_conflict: bool,
    pub lines_added: usize,
    pub lines_removed: usize,
    /// For a [`crate::UiNode::Diff`]. Empty when it is no text.
    pub lines: Vec<DiffLine>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BranchChange {
    Added,
    Changed,
    Removed,
}
