//! The lines of a conversation.

use serde::{Deserialize, Serialize};

/// Something in a conversation: words of a person, or news about who came and went.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct ChatLine {
    /// Such as `14:02`.
    #[serde(default)]
    pub time: String,
    /// The name of the person. Empty for news.
    #[serde(default)]
    pub who: String,
    pub text: String,
    #[serde(default)]
    pub kind: ChatKind,
    /// Picks the color of the name, so that the same person always has the same one.
    #[serde(default)]
    pub tone: u32,
    /// The person at this computer wrote it.
    #[serde(default)]
    pub own: bool,
    /// It is for the person at this computer, so they should see it.
    #[serde(default)]
    pub calls: bool,
    /// Parts of the text that look different, in their order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub marks: Vec<ChatMark>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChatKind {
    #[default]
    Said,
    /// What somebody does, as in `* Ana waves`.
    Did,
    /// Words of a program, or for the attention of all.
    Notice,
    News,
    Problem,
    /// A line across the page with words in it, such as a date.
    Divider,
}

/// Counts letters and not bytes, from 0. `to` is the one after the last.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatMark {
    pub from: usize,
    pub to: usize,
    pub look: MarkLook,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MarkLook {
    Strong,
    /// An address. A click sends it.
    Link,
}
