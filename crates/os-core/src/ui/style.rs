//! The small choices inside of a widget: styles, kinds and icons.

use serde::{Deserialize, Serialize};

use crate::handing::Values;
use crate::terminal::Ink;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TextStyle {
    #[default]
    Normal,
    Heading,
    /// For the most important words among others.
    Strong,
    Dim,
    Mono,
    Error,
    /// A word in a small box, such as how far an order is.
    Badge,
}

/// What something means. Each theme has a color for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Tone {
    /// Nothing special.
    #[default]
    Neutral,
    Good,
    /// Needs a look soon.
    Warning,
    /// Wrong, late or lost, or what a button would destroy.
    Bad,
}

impl Tone {
    pub fn is_neutral(&self) -> bool {
        *self == Tone::Neutral
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TextAlign {
    #[default]
    Left,
    Right,
}

/// How large a `BitmapBox` is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PictureFit {
    /// One pixel is one logical pixel.
    #[default]
    None,
    /// The whole picture is visible in the space that the window has for it. It is never enlarged.
    Page,
    /// As wide as its space, inside a `Scroll`.
    Width,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChartKind {
    /// How something goes on, such as the load of the processor.
    Line,
    /// To compare a few numbers, such as the days of a week.
    Bars,
}

/// One of several rows of numbers in a chart, such as the costs beside the income.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Series {
    pub label: String,
    pub values: Vec<f64>,
    /// Without one it has a color that is different from its neighbours.
    #[serde(default, skip_serializing_if = "Tone::is_neutral")]
    pub tone: Tone,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TerminalLine {
    pub text: String,
    #[serde(default)]
    pub style: LineStyle,
    /// From left to right.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub colors: Vec<Ink>,
}

impl TerminalLine {
    pub fn new(text: impl Into<String>, style: LineStyle) -> Self {
        TerminalLine { text: text.into(), style, colors: Vec::new() }
    }
}

/// An entry of a [`super::UiNode::Feed`].
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct FeedRow {
    /// Who or what it is, such as the sender.
    pub title: String,
    /// What it is about, such as the subject.
    pub line: String,
    /// More of it, in a quiet color, as far as there is room.
    pub start: String,
    /// At the right end, such as a date.
    pub note: String,
    /// Small signs before the note.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub icons: Vec<IconName>,
    /// New, so it stands out.
    pub strong: bool,
    /// Chosen together with others.
    pub marked: bool,
    /// The label of a dotted button: a suggestion, that Tab accepts in the selected row.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub hint: String,
    /// What it has for other windows, see `gives` of [`super::UiNode::Table`].
    #[serde(skip_serializing_if = "Values::is_empty", deserialize_with = "crate::handing::given")]
    pub gives: Values,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LineStyle {
    #[default]
    Output,
    /// A command that was entered, with the prompt that it had: `~/notes $ ls`.
    Command,
    Error,
    Dim,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ButtonKind {
    #[default]
    Normal,
    Primary,
    /// Something that nobody has to do, such as a step that an app suggests. Drawn dotted.
    Ghost,
    /// Appears next to an error and asks the agent to repair it.
    Fix,
    /// Text without a frame, for what is seldom needed.
    Plain,
    /// The label is in the accent color, such as on the operators of a calculator.
    Accent,
    /// Shows only while the pointer is on its row or the keyboard on it, such as the button that
    /// removes a task.
    Quiet,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IconName {
    Folder,
    File,
    Notes,
    Terminal,
    Globe,
    Gear,
    Trash,
    Computer,
    Agent,
    Info,
    Warning,
    Question,
    Calculator,
    Todo,
    Clock,
    Plus,
    Up,
    Undo,
    Redo,
    Target,
    Stop,
    Close,
    Back,
    Forward,
    Reload,
    Home,
    Star,
    Search,
    Save,
    Pencil,
    Check,
    Copy,
    Cut,
    Paste,
    Pin,
    NewFolder,
    Menu,
    Picture,
    Shapes,
    Palette,
    Bell,
    Lock,
    Play,
    Pause,
    Sun,
    Moon,
    Chart,
    Pulse,
    Calendar,
    Apps,
    ZoomIn,
    ZoomOut,
    Fit,
    Import,
    Export,
    Tag,
    Key,
    Keyboard,
    Mail,
    Inbox,
    Send,
    Reply,
    ReplyAll,
    Archive,
    Attach,
    Snooze,
    Users,
    Chat,
    Hash,
    Share,
    Laptop,
    Person,
    Store,
    Link,
    Cast,
    Table,
    Feather,
    /// Something that the agent knows how to do.
    Skill,
    Bold,
    Italic,
    Underlined,
    Struck,
    AlignStart,
    AlignCenter,
    AlignEnd,
    Bullets,
    Numbers,
    Quote,
    Contents,
    /// The logo of SalmOS.
    Salmos,
}
