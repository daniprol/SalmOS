//! The widget tree. An app describes its window with these nodes and never draws pixels.
//! People see them drawn in a theme. Agents read and send the same tree as JSON.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::diff::DiffLine;
use crate::event::{Actor, Message};
use crate::terminal::{Cursor, Ink};

/// One widget. `id` is the name of the message that the widget sends (see [`Interaction`]).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum UiNode {
    // Containers
    /// The root of every app's view. The OS decides the final `id` and position. An app may
    /// set `w` and `h` to ask for a size when it opens.
    Window {
        #[serde(default)]
        id: String,
        title: String,
        #[serde(default)]
        x: i32,
        #[serde(default)]
        y: i32,
        #[serde(default)]
        w: i32,
        #[serde(default)]
        h: i32,
        #[serde(default)]
        modal: bool,
        /// Without space between the frame and the content.
        #[serde(default)]
        flush: bool,
        #[serde(default)]
        children: Vec<UiNode>,
    },
    Row {
        /// Pixels between children. The theme decides when it is left out.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        gap: Option<u16>,
        #[serde(default)]
        children: Vec<UiNode>,
    },
    Column {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        gap: Option<u16>,
        #[serde(default)]
        children: Vec<UiNode>,
    },
    /// Children one after the other, like the words on a page: they go on in the next line when
    /// this one is full. A `Text` or `Link` can break anywhere between two words.
    Flow {
        #[serde(default)]
        children: Vec<UiNode>,
    },
    SplitPane {
        /// The share of the width that `left` gets, from 0.0 to 1.0.
        ratio: f32,
        left: Box<UiNode>,
        right: Box<UiNode>,
    },
    /// Equal cells, filled row by row.
    Grid {
        cols: u16,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        gap: Option<u16>,
        #[serde(default)]
        children: Vec<UiNode>,
    },
    /// A frame with a label. Without a label it is a box, such as a display.
    Group {
        label: String,
        #[serde(default)]
        children: Vec<UiNode>,
    },
    Scroll {
        id: String,
        /// Starts at the end instead of the top, for logs and conversations.
        #[serde(default)]
        follow: bool,
        #[serde(default)]
        children: Vec<UiNode>,
    },
    Tabs {
        id: String,
        labels: Vec<String>,
        #[serde(default)]
        selected_index: usize,
        /// The content of the selected page only.
        #[serde(default)]
        children: Vec<UiNode>,
    },

    // Content
    Text {
        content: String,
        #[serde(default)]
        style: TextStyle,
        #[serde(default)]
        align: TextAlign,
    },
    Icon {
        id: String,
        name: IconName,
        #[serde(default)]
        label: String,
    },
    Progress {
        value: f32,
        max: f32,
    },
    /// A small chart, as wide as its place. Zero is at the bottom.
    Chart {
        kind: ChartKind,
        values: Vec<f64>,
        /// Below the chart, spread over its width: one for each bar, or a few for a line.
        #[serde(default)]
        labels: Vec<String>,
        /// The value at the top edge. Without it that is the largest value.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        max: Option<f64>,
        /// A dashed line at this value, such as a budget.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        limit: Option<f64>,
    },
    /// Old and new lines, side by side where there is room. As high as its content, so it belongs
    /// in a `Scroll`.
    Diff {
        lines: Vec<DiffLine>,
    },
    Separator,
    /// Raw 0x00RRGGBB pixels, for content that has no widgets, such as a picture.
    BitmapBox {
        w: u32,
        h: u32,
        /// In JSON a list of numbers, or a text with six hexadecimal digits for each pixel.
        #[serde(with = "crate::picture::pixels")]
        pixels: Vec<u32>,
        #[serde(default)]
        fit: PictureFit,
    },

    /// A small desktop in another theme. A click chooses it.
    Preview {
        id: String,
        theme: String,
        #[serde(default)]
        label: String,
        #[serde(default)]
        selected: bool,
    },

    // Controls
    /// Words that can be clicked, usually inside a `Flow`.
    Link {
        id: String,
        label: String,
        #[serde(default)]
        style: TextStyle,
    },
    Button {
        id: String,
        label: String,
        #[serde(default)]
        kind: ButtonKind,
        #[serde(default)]
        disabled: bool,
        /// With an empty label the button is only the icon, for toolbars.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        icon: Option<IconName>,
        /// What the button does, shown while the pointer rests on it.
        #[serde(default)]
        tip: String,
        /// Drawn as switched on.
        #[serde(default)]
        active: bool,
    },
    Input {
        id: String,
        #[serde(default)]
        value: String,
        #[serde(default)]
        placeholder: String,
        /// More than 1 makes it a text editor.
        #[serde(default = "one")]
        rows: u16,
        /// Without a box around it, for a page to write on.
        #[serde(default)]
        plain: bool,
        /// `Normal` or `Heading`.
        #[serde(default)]
        style: TextStyle,
        /// For a key: shows stars, and sends the text only when Enter is pressed. Only the OS can
        /// receive it, with the id `os.secret:<name>`. See [`crate::Secrets`]. Lua has no word for
        /// it.
        #[serde(default)]
        secret: bool,
    },
    /// A command line with its output above it. It fills its window.
    ///
    /// It sends what is typed as [`Interaction::Type`], Enter as [`Interaction::Submit`], and
    /// the other keys that matter there as [`Interaction::Key`].
    Terminal {
        id: String,
        #[serde(default)]
        lines: Vec<TerminalLine>,
        /// Stands before the text that is being typed, such as `~/notes $`.
        #[serde(default)]
        prompt: String,
        #[serde(default)]
        value: String,
        /// A command runs, so there is no prompt.
        #[serde(default)]
        busy: bool,
        /// That command gets the keys, as `os.type`, and shows them itself if it wants to.
        #[serde(default)]
        program: bool,
        /// Where the program's cursor is.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        cursor: Option<Cursor>,
        /// A Fix button after the last line. Only the OS sets it.
        #[serde(default)]
        fix: bool,
    },
    Checkbox {
        id: String,
        label: String,
        #[serde(default)]
        checked: bool,
        /// A task: checked means done, so its label is dim and struck through.
        #[serde(default)]
        done_style: bool,
    },
    /// Chooses a number by its place between two others.
    Slider {
        id: String,
        value: f64,
        #[serde(default)]
        min: f64,
        #[serde(default = "hundred")]
        max: f64,
        /// The distance between two values that can be chosen.
        #[serde(default = "one_step")]
        step: f64,
    },
    Radio {
        id: String,
        options: Vec<String>,
        #[serde(default)]
        selected_index: usize,
    },
    Select {
        id: String,
        options: Vec<String>,
        #[serde(default)]
        selected_index: usize,
    },
    Menu {
        id: String,
        label: String,
        /// The item `"-"` is a dividing line.
        items: Vec<String>,
        /// One per item, also for the lines, or none at all.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        icons: Vec<IconName>,
    },
    List {
        id: String,
        items: Vec<String>,
        /// One per item, or none at all.
        #[serde(default)]
        icons: Vec<IconName>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        selected_index: Option<usize>,
    },
    Table {
        id: String,
        headers: Vec<String>,
        rows: Vec<Vec<String>>,
        /// One per row, or none at all.
        #[serde(default)]
        icons: Vec<IconName>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        selected_index: Option<usize>,
    },

    // Only the OS may create this one. See `contains_os_only`.
    /// The question a person must answer before something destructive happens.
    Permission {
        /// Needed for the answer. Guests on other computers get an empty one: they see that
        /// somebody is being asked, and have no buttons.
        id: String,
        /// Who asks, written like [`Actor`].
        actor: String,
        /// The whole question as a sentence, such as `The agent wants to delete a.txt`.
        action: String,
        /// Why it asks although its mode is Auto or YOLO, in a sentence. Usually empty.
        #[serde(default, skip_serializing_if = "String::is_empty")]
        because: String,
        detail: String,
        /// The third answer, such as `Always for this file`: `os.permit` with `"always": true`.
        /// Empty when a yes only counts once.
        #[serde(default)]
        lasting: String,
        /// What changes in the files that this is about.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        diff: Vec<DiffLine>,
    },
}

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
    /// A suggestion from the agent, drawn dotted. `Tab` accepts it.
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
}

fn one() -> u16 {
    1
}

fn hundred() -> f64 {
    100.0
}

fn one_step() -> f64 {
    1.0
}

impl UiNode {
    /// A window as an app returns it. The OS decides its id and place.
    pub fn window(title: &str, children: Vec<UiNode>) -> Self {
        UiNode::Window {
            id: String::new(),
            title: title.into(),
            x: 0,
            y: 0,
            w: 0,
            h: 0,
            modal: false,
            flush: false,
            children,
        }
    }

    pub fn text(content: impl Into<String>, style: TextStyle) -> Self {
        UiNode::Text { content: content.into(), style, align: TextAlign::Left }
    }

    pub fn button(id: &str, label: &str, kind: ButtonKind) -> Self {
        UiNode::Button {
            id: id.into(),
            label: label.into(),
            kind,
            disabled: false,
            icon: None,
            tip: String::new(),
            active: false,
        }
    }

    /// A button for toolbars. `tip` says what it does.
    pub fn icon_button(id: &str, icon: IconName, tip: &str, enabled: bool) -> Self {
        UiNode::Button {
            id: id.into(),
            label: String::new(),
            kind: ButtonKind::Normal,
            disabled: !enabled,
            icon: Some(icon),
            tip: tip.into(),
            active: false,
        }
    }

    pub fn input(id: &str, value: &str, placeholder: &str) -> Self {
        UiNode::Input {
            id: id.into(),
            value: value.into(),
            placeholder: placeholder.into(),
            rows: 1,
            plain: false,
            style: TextStyle::Normal,
            secret: false,
        }
    }

    /// The nodes directly inside this one.
    pub fn children(&self) -> Vec<&UiNode> {
        match self {
            UiNode::Window { children, .. }
            | UiNode::Row { children, .. }
            | UiNode::Column { children, .. }
            | UiNode::Grid { children, .. }
            | UiNode::Flow { children }
            | UiNode::Group { children, .. }
            | UiNode::Scroll { children, .. }
            | UiNode::Tabs { children, .. } => children.iter().collect(),
            UiNode::SplitPane { left, right, .. } => vec![left, right],
            _ => Vec::new(),
        }
    }

    /// The widget's id, for the widgets that have one.
    pub fn id(&self) -> Option<&str> {
        match self {
            UiNode::Window { id, .. }
            | UiNode::Scroll { id, .. }
            | UiNode::Tabs { id, .. }
            | UiNode::Icon { id, .. }
            | UiNode::Link { id, .. }
            | UiNode::Button { id, .. }
            | UiNode::Input { id, .. }
            | UiNode::Terminal { id, .. }
            | UiNode::Preview { id, .. }
            | UiNode::Checkbox { id, .. }
            | UiNode::Slider { id, .. }
            | UiNode::Radio { id, .. }
            | UiNode::Select { id, .. }
            | UiNode::Menu { id, .. }
            | UiNode::List { id, .. }
            | UiNode::Table { id, .. }
            | UiNode::Permission { id, .. } => Some(id),
            _ => None,
        }
    }

    /// Finds a widget by id in this tree.
    pub fn find(&self, wanted: &str) -> Option<&UiNode> {
        if self.id() == Some(wanted) {
            return Some(self);
        }
        self.children().into_iter().find_map(|child| child.find(wanted))
    }

    /// True when the tree has the node that only the OS may create. App and agent trees that do
    /// are rejected, so that nobody can fake a permission question.
    pub fn contains_os_only(&self) -> bool {
        matches!(self, UiNode::Permission { .. })
            || self.children().into_iter().any(UiNode::contains_os_only)
    }
}

/// Everything on the screen, back to front. This is what a renderer draws, what a remote
/// viewer receives and what an agent inspects.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Desktop {
    pub theme: String,
    /// The taskbar: a `Row`. The renderer adds the Ask button and the clock.
    pub bar: Option<UiNode>,
    /// Desktop icons, one per app.
    pub icons: Vec<UiNode>,
    /// The visible windows. The last one is in front.
    pub windows: Vec<UiNode>,
    /// The id of the window that gets the keyboard.
    pub focused: Option<String>,
    /// The permission question being asked, if any.
    pub permission: Option<UiNode>,
    /// What the agent box shows.
    #[serde(default)]
    pub agent: AgentStatus,
}

/// The conversation with the agent, and whether there is an agent at all.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct AgentStatus {
    pub connected: bool,
    /// Why it is paused, in a sentence.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub paused: Option<String>,
    /// Oldest first.
    pub exchanges: Vec<Exchange>,
}

/// One request to the agent and what became of it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Exchange {
    /// Stays the same while the rest changes.
    pub id: String,
    /// The window that the request is about, or `desktop`.
    pub window_id: String,
    /// The title that the window had then. Empty for `desktop`.
    pub window_title: String,
    pub request: String,
    /// What the agent did for it, in a few words each.
    pub steps: Vec<String>,
    /// What the agent said.
    pub reply: String,
    pub outcome: Outcome,
    /// The window that asked shows the answer itself, so the agent box need not open for it.
    #[serde(default)]
    pub shown_in_window: bool,
    /// `os.travel` to here takes back everything that the task changed. Only as long as nothing
    /// else has changed since.
    #[serde(default)]
    pub undo_to: Option<usize>,
    /// Set together with `undo_to` when the work changed texts, code or data. Then `ReadChanges`
    /// from there to this position shows what is different.
    #[serde(default)]
    pub compare_to: Option<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    /// Another request comes first.
    Waiting,
    Working,
    Done,
    /// The person stopped it, or closed the window.
    Stopped,
    Failed(String),
}

impl Outcome {
    /// Whether there is more to come.
    pub fn is_open(&self) -> bool {
        matches!(self, Outcome::Waiting | Outcome::Working)
    }
}

impl Exchange {
    /// The agent's words, or else what it did: `Done. Changed Notes, wrote a.txt.`
    pub fn said(&self) -> String {
        /// A longer list says how much is missing.
        const MAX_STEPS: usize = 4;
        if !self.reply.is_empty() || self.steps.is_empty() {
            return if self.reply.is_empty() { "Done.".into() } else { self.reply.clone() };
        }
        let mut said = String::from("Done. ") + &self.steps[0];
        for step in &self.steps[1..self.steps.len().min(MAX_STEPS)] {
            let mut letters = step.chars();
            let first = letters.next().map(|first| first.to_lowercase().to_string());
            said += &format!(", {}{}", first.unwrap_or_default(), letters.as_str());
        }
        match self.steps.len().saturating_sub(MAX_STEPS) {
            0 => said + ".",
            more => format!("{said}, and {more} more."),
        }
    }
}

impl AgentStatus {
    /// The request that the agent works on now. A paused agent works on nothing.
    pub fn working(&self) -> Option<&Exchange> {
        if self.paused.is_some() {
            return None;
        }
        self.exchanges.iter().find(|exchange| exchange.outcome == Outcome::Working)
    }
}

/// What a person did to a widget. The mouse, the keyboard, the headless prompt and remote
/// viewers all turn into messages here, so an app can't tell them apart.
#[derive(Debug, Clone, PartialEq)]
pub enum Interaction {
    /// A button, link or icon was pressed.
    Click,
    /// The text of an input changed.
    Type(String),
    /// Enter was pressed in a single-line input or a terminal.
    Submit(String),
    /// A key in a terminal: `up`, `down`, `clear` (Ctrl+L) or `stop` (Ctrl+C).
    Key(&'static str),
    Toggle(bool),
    /// A slider was let go at this value.
    Slide(f64),
    /// An entry of a list, table, menu, select, radio or tabs was chosen.
    Pick(usize),
    /// An entry of a list or table was double-clicked.
    Open(usize),
}

impl Interaction {
    /// The message that a widget sends.
    ///
    /// The widget's id is the message type. An id with a colon carries an argument, so the
    /// button `delete:3` sends `delete` with `{"arg": "3"}`.
    pub fn into_message(self, actor: Actor, window_id: &str, widget_id: &str) -> Message {
        let mut payload = match self {
            Interaction::Click => json!({}),
            Interaction::Type(value) => json!({ "value": value }),
            Interaction::Submit(value) => json!({ "value": value, "submit": true }),
            Interaction::Key(key) => json!({ "key": key }),
            Interaction::Toggle(checked) => json!({ "checked": checked }),
            Interaction::Slide(value) => json!({ "value": plain_number(value) }),
            Interaction::Pick(index) => json!({ "index": index }),
            Interaction::Open(index) => json!({ "index": index, "open": true }),
        };
        let msg_type = match widget_id.split_once(':') {
            Some((name, arg)) => {
                payload["arg"] = Value::from(arg);
                name
            }
            None => widget_id,
        };
        Message::new(actor, window_id, msg_type, payload)
    }
}

/// `40` and not `40.0`, because an app may show the number as it is.
fn plain_number(value: f64) -> Value {
    let is_whole = value.fract() == 0.0 && value.abs() < 2f64.powi(53);
    if is_whole { json!(value as i64) } else { json!(value) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_short_tree_from_an_agent_is_enough() {
        let node: UiNode = serde_json::from_value(json!({
            "type": "column",
            "children": [
                { "type": "text", "content": "Hello" },
                { "type": "button", "id": "save", "label": "Save", "kind": "ghost" }
            ]
        }))
        .unwrap();
        assert!(matches!(
            node.find("save"),
            Some(UiNode::Button { kind: ButtonKind::Ghost, disabled: false, .. })
        ));
    }

    #[test]
    fn os_only_nodes_are_found_at_any_depth() {
        let fake = UiNode::Permission {
            id: "p".into(),
            actor: "human".into(),
            action: "Delete".into(),
            because: String::new(),
            detail: String::new(),
            lasting: String::new(),
            diff: Vec::new(),
        };
        let tree = UiNode::Group {
            label: "Harmless".into(),
            children: vec![UiNode::Row { gap: None, children: vec![fake] }],
        };
        assert!(tree.contains_os_only());
        assert!(!UiNode::Separator.contains_os_only());
    }

    #[test]
    fn widget_ids_become_messages() {
        let message = Interaction::Click.into_message(Actor::Human, "todo", "delete:3");
        assert_eq!(message.msg_type, "delete");
        assert_eq!(message.payload, json!({ "arg": "3" }));

        let message = Interaction::Submit("ls".into()).into_message(Actor::Human, "t", "line");
        assert_eq!(message.payload, json!({ "value": "ls", "submit": true }));

        for (value, sent) in [(40.0, json!(40)), (0.5, json!(0.5))] {
            let message = Interaction::Slide(value).into_message(Actor::Human, "t", "volume");
            assert_eq!(message.payload, json!({ "value": sent }));
        }
    }
}
