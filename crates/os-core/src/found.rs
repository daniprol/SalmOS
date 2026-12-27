//! What the search in the Ctrl+K box finds.

use serde::{Deserialize, Serialize};

use crate::event::Message;
use crate::ui::IconName;

/// One result. It belongs to the person who typed the words, so it is not a part of the
/// [`crate::Desktop`] that everybody sees.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Found {
    pub icon: IconName,
    /// The name of the app, window, file or step.
    pub title: String,
    /// What it is or where it is, such as `App`, `in notes` or the line that matched.
    pub detail: String,
    /// The words are the start of a word in its name. Only then may Enter open it without the
    /// person choosing it first. Otherwise Enter asks the agent.
    pub by_name: bool,
    /// What opens it.
    pub message: Message,
    /// Instead of opening something, this becomes the text in the box, such as when somebody types `@mar`.
    #[serde(default)]
    pub fill: Option<String>,
}
