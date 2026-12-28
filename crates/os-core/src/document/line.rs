//! A line of a document, with what is special about some of its letters.

use serde::{Deserialize, Serialize};

use super::comments::Comment;
use super::lists::InList;
use super::looks::CellMark;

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
    /// What people have written beside its words.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub comments: Vec<Comment>,
    /// What the cells of a [`LineKind::Row`] look like, or the columns of a [`LineKind::Sheet`].
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cells: Vec<CellMark>,
    /// Its place in a list, where the file says more than its kind does.
    #[serde(default, skip_serializing_if = "InList::is_usual")]
    pub list: InList,
    #[serde(default, skip_serializing_if = "Align::is_start")]
    pub align: Align,
    /// Which line it was, from 0, in a file that is no text, see [`super::FileFormat`]. It stays the same when its text
    /// changes. `None` for a new line, and always in a text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub origin: Option<u64>,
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
    /// The name of a sheet. Its rows come after it.
    Sheet,
    /// The cells of one row, with [`CELL`](super::cells::CELL) between them.
    Row,
    /// A name for cells or for a formula, which comes after it, and the sheet that it is for. Before the first sheet.
    Name,
}

/// The side of the page that a paragraph is on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Align {
    /// Where its letters begin, which is the left side in most languages.
    #[default]
    Start,
    Center,
    End,
    /// Both sides are straight.
    Both,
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
    /// Somebody has written a comment about it.
    Commented,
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

impl Align {
    fn is_start(&self) -> bool {
        *self == Align::Start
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
        comments: Vec<Comment>,
        #[serde(default)]
        cells: Vec<CellMark>,
        #[serde(default)]
        list: InList,
        #[serde(default)]
        align: Align,
        #[serde(default)]
        origin: Option<u64>,
    },
}

impl From<Written> for Line {
    fn from(written: Written) -> Self {
        match written {
            Written::Text(text) => Line::from(&*text),
            Written::Line { text, kind, marks, comments, cells, list, align, origin } => {
                Line { text, kind, marks, comments, cells, list, align, origin }
            }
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

/// The lines of a row that has another text now. What is special about the row stays.
pub fn rewritten(old: &[Line], text: &str) -> Vec<Line> {
    let mut lines = lines_of(text);
    if let (Some(old), Some(new)) = (old.first(), lines.first_mut()) {
        *new = Line { text: std::mem::take(&mut new.text), ..old.clone() };
    }
    lines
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
