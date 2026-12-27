//! A line of a document, with what is special about some of its letters.

use serde::{Deserialize, Serialize};

/// A line of code, or a paragraph. In JSON a line without marks can be just its text.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(from = "Written")]
pub struct Line {
    pub text: String,
    #[serde(default, skip_serializing_if = "LineKind::is_plain")]
    pub kind: LineKind,
    /// Parts of the text that look different, in their order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub marks: Vec<Mark>,
    /// Which line it was, from 0, in a file that is no text, see [`super::FileFormat`]. It stays the same when its text
    /// changes. `None` for a new line, and always in a text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub origin: Option<u32>,
}

/// What a line is on a page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LineKind {
    #[default]
    Plain,
    /// From 1, the largest, to 6.
    Heading(u8),
    Bullet,
    Numbered,
    Quote,
    Code,
}

/// Counts letters and not bytes, from 0. `to` is the one after the last.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Mark {
    pub from: usize,
    pub to: usize,
    pub look: MarkLook,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MarkLook {
    // Styles, which a person chooses.
    Bold,
    Italic,
    Underlined,
    Struck,
    /// Letters of equal width in a sentence.
    Code,
    // Parts of a program. The theme has a color for each.
    Keyword,
    Type,
    Function,
    Words,
    Number,
    Comment,
    Name,
    /// Such as `**` in a Markdown file. A page shows it only where the person writes.
    Sign,
    // What the OS points at.
    Link,
    Found,
    Problem,
}

impl MarkLook {
    /// Whether a person chose it, and it is not only a color.
    pub fn is_style(&self) -> bool {
        matches!(
            self,
            MarkLook::Bold
                | MarkLook::Italic
                | MarkLook::Underlined
                | MarkLook::Struck
                | MarkLook::Code
        )
    }
}

impl LineKind {
    fn is_plain(&self) -> bool {
        *self == LineKind::Plain
    }
}

/// How a line can be written in JSON.
#[derive(Deserialize)]
#[serde(untagged)]
enum Written {
    Text(String),
    Line {
        text: String,
        #[serde(default)]
        kind: LineKind,
        #[serde(default)]
        marks: Vec<Mark>,
        #[serde(default)]
        origin: Option<u32>,
    },
}

impl From<Written> for Line {
    fn from(written: Written) -> Self {
        match written {
            Written::Text(text) => Line::from(&*text),
            Written::Line { text, kind, marks, origin } => Line { text, kind, marks, origin },
        }
    }
}

impl From<&str> for Line {
    fn from(text: &str) -> Self {
        Line { text: text.into(), ..Line::default() }
    }
}

/// The lines of a text. There is always one, and a text that ends with a line break has an empty one at the
/// end, so nothing is lost.
pub fn lines_of(text: &str) -> Vec<Line> {
    text.split('\n').map(Line::from).collect()
}

/// The text of these lines, without their marks.
pub fn text_of(lines: &[Line]) -> String {
    let mut text = String::with_capacity(lines.iter().map(|line| line.text.len() + 1).sum());
    for (index, line) in lines.iter().enumerate() {
        if index > 0 {
            text.push('\n');
        }
        text.push_str(&line.text);
    }
    text
}
