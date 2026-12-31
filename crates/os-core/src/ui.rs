//! The widget tree. An app describes its window with these nodes and never draws pixels.
//! People see them drawn in a theme. Agents read and send the same tree as JSON.
//!
//! - [`style`]: the small choices inside of a widget, such as its icon.
//! - [`node`]: making widgets, and looking around in a tree.
//! - [`steps`]: what an agent does, line by line.
//! - [`chat_log`]: what people say to each other.
//! - [`menu`]: what a right click offers.
//! - [`notice`]: what an app tells the person while they look at something else.
//! - [`desktop`]: the whole screen.
//! - [`interaction`]: what a person does to a widget.

mod chat_log;
mod desktop;
mod interaction;
mod menu;
mod node;
mod notice;
mod steps;
mod style;

use serde::{Deserialize, Serialize};

use crate::diff::DiffLine;
use crate::document::{DocumentLook, Seen, Selection};
use crate::handing::Values;
use crate::language::Language;
use crate::taking::Takes;
use crate::terminal::Cursor;
pub use chat_log::{ChatKind, ChatLine, ChatMark, MarkLook};
pub use desktop::{
    AgentStatus, Desktop, Outlined, OutlinedPart, WINDOW_BUTTON, WindowSign, window_button_id,
};
pub use interaction::{Interaction, RECORD_KEYS, USE_SKILL};
pub use menu::{ASK_VIEW, MenuItem, TITLE_MENU, WidgetMenu};
pub use node::GIVING_ROW;
pub use notice::Notice;
pub use steps::{Stage, StepItem};
pub use style::{
    ButtonKind, ChartKind, FeedRow, IconName, LineStyle, PictureFit, Series, TerminalLine,
    TextAlign, TextStyle, Tone,
};

/// What the ids of widgets in a [`UiNode::Part`] begin with: `os.part:<window>/<part>:<id>`.
pub const PART: &str = "os.part";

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
        /// What a right click on its widgets offers.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        menus: Vec<WidgetMenu>,
        /// What the window does with files that the person drops on it or pastes.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        takes: Vec<Takes>,
        #[serde(default)]
        children: Vec<UiNode>,
    },
    Row {
        /// What the row has, by name, for other windows, when it is about one thing, such as one bill. People can drag it
        /// there then, see [`crate::handing`].
        #[serde(
            default,
            skip_serializing_if = "Values::is_empty",
            deserialize_with = "crate::handing::given"
        )]
        gives: Values,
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
        /// The person can drag the line between both sides. With an id the app hears about it, when it is let
        /// go: [`Interaction::Slide`] with the new ratio.
        #[serde(default, skip_serializing_if = "String::is_empty")]
        id: String,
        /// The share of the width that `left` gets, from 0.0 to 1.0.
        ratio: f32,
        left: Box<UiNode>,
        right: Box<UiNode>,
    },
    /// Equal cells, filled row by row.
    Grid {
        cols: u16,
        /// The least width of a cell. In a narrow window there are fewer columns then.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        least: Option<u16>,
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
        /// With a cross on each tab, that sends [`Interaction::Close`].
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        closable: bool,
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
        #[serde(default, skip_serializing_if = "Tone::is_neutral")]
        tone: Tone,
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
        #[serde(default, skip_serializing_if = "Tone::is_neutral")]
        tone: Tone,
    },
    /// A small chart, as wide as its place. Zero is at the bottom. The pointer shows the numbers.
    Chart {
        /// With an id, a click on a bar or a point sends [`Interaction::Point`].
        #[serde(default, skip_serializing_if = "String::is_empty")]
        id: String,
        kind: ChartKind,
        /// The numbers, when there is one series.
        #[serde(default)]
        values: Vec<f64>,
        /// Several rows of numbers in the same chart, instead of `values`. Their names are above it.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        series: Vec<Series>,
        #[serde(default, skip_serializing_if = "Tone::is_neutral")]
        tone: Tone,
        /// Below the chart, spread over its width: one for each bar, or a few for a line.
        #[serde(default)]
        labels: Vec<String>,
        /// The value at the top edge. Without it that is the largest value.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        max: Option<f64>,
        /// A dashed line at this value, such as a budget.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        limit: Option<f64>,
        /// The height of the drawing, when the usual one doesn't fit.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        h: Option<u16>,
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
        /// With an id, it is the picture of a web page, and the page gets the mouse and the keys of
        /// the person as `os.touch`. It fills its space, however many pixels it has. Only the OS sets it.
        #[serde(default, skip_serializing_if = "String::is_empty")]
        id: String,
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
        /// `Bad` is for what can't be taken back.
        #[serde(default, skip_serializing_if = "Tone::is_neutral")]
        tone: Tone,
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
        /// it, so it is not in the tree that a patch gets.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        secret: bool,
        /// The first click selects all of the text, because it is usually replaced and not changed,
        /// such as an address. When it appears in an open window, it gets the keyboard, like that too.
        #[serde(default)]
        select_all: bool,
        /// For a line that belongs to a conversation: it has the keyboard when nothing else has it,
        /// and Tab, Up and Down go to the app as [`Interaction::Key`].
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        keys: bool,
        /// Whoever uses the window from another computer has a text of their own here, and the app only
        /// hears what they enter. For words that somebody else must not see or change halfway.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        own: bool,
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
    /// A field for a day, with a calendar that opens below it. It sends the day as [`Interaction::Type`], or an
    /// empty text.
    DateInput {
        id: String,
        /// Such as `2027-03-01`, or empty.
        #[serde(default)]
        value: String,
        /// Shown while there is no day.
        #[serde(default)]
        placeholder: String,
        /// The first and the last day that can be chosen.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        min: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        max: Option<String>,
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
        /// A short text at the right end of each row, such as a number of unread messages. One per
        /// item, or none at all.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        notes: Vec<String>,
        /// How far each item is below another one, such as a file in a folder. One per item, or none at all.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        depths: Vec<u8>,
        /// What each item means, such as `Bad` for a bill that is late. Its note has the color then, when it has
        /// one. One per item, or none at all.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        tones: Vec<Tone>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        selected_index: Option<usize>,
        /// See `Table`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        selected: Option<Vec<usize>>,
        /// See `Table`.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        drops: Vec<usize>,
        /// See `Table`.
        #[serde(
            default,
            skip_serializing_if = "Vec::is_empty",
            deserialize_with = "crate::handing::all_given"
        )]
        gives: Vec<Values>,
    },
    Table {
        id: String,
        headers: Vec<String>,
        rows: Vec<Vec<String>>,
        /// One per row, or none at all.
        #[serde(default)]
        icons: Vec<IconName>,
        /// What each row means, such as `Bad` for a bill that is late. One per row, or none at all.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        tones: Vec<Tone>,
        /// The index of the column that has the color of the row's tone, as a label. Without it the whole row has it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        tone_column: Option<usize>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        selected_index: Option<usize>,
        /// All selected rows. With this, even when it is empty, a person can select several rows, and
        /// drag them. Then clicks and keys send [`Interaction::Choose`] instead of `Pick`, and
        /// `selected_index` is the row that the arrow keys go on from.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        selected: Option<Vec<usize>>,
        /// The rows on which the selected rows of this window can be dropped, such as folders. See
        /// [`Interaction::Drop`].
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        drops: Vec<usize>,
        /// What each row has, by name, for other windows, when that is more or something else than what it shows. See
        /// [`crate::handing`]. One per row, or none at all.
        #[serde(
            default,
            skip_serializing_if = "Vec::is_empty",
            deserialize_with = "crate::handing::all_given"
        )]
        gives: Vec<Values>,
    },
    /// Lines with a sign for how far each one is, such as the steps of an agent.
    Steps {
        id: String,
        items: Vec<StepItem>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        selected_index: Option<usize>,
        /// Shows the end until somebody scrolls up.
        #[serde(default)]
        follow: bool,
    },
    /// A long list with a few words about each entry, such as the conversations in a mailbox. It fills its
    /// place, and has only the rows around what is visible: it asks for others with
    /// [`Interaction::Need`].
    ///
    /// All indexes count from the start of the whole list. Letters that are pressed while it has the
    /// keyboard come as [`Interaction::Letter`], so that an app can have a key for each action.
    Feed {
        id: String,
        rows: Vec<FeedRow>,
        /// The index of the first of `rows`.
        #[serde(default)]
        first: usize,
        /// How long the whole list is.
        #[serde(default)]
        total: usize,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        selected_index: Option<usize>,
    },
    /// An open document, for reading and writing. It fills its place. The app only says which one: the OS puts
    /// in the lines, takes what is typed, and saves it. See [`crate::document`].
    Document {
        id: String,
        /// Opened with [`crate::Command::OpenDocument`] before.
        path: String,
        #[serde(default)]
        look: DocumentLook,
        /// Which sheet of a book, by its name. Without one it is the first.
        #[serde(default, skip_serializing_if = "String::is_empty")]
        sheet: String,
        /// Goes there and selects this, whenever it changes.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        show: Option<Selection>,
        /// Words that are marked wherever they are.
        #[serde(default, skip_serializing_if = "String::is_empty")]
        find: String,
        /// Another version of it, which is open too. What is different shows between the lines.
        #[serde(default, skip_serializing_if = "String::is_empty")]
        against: String,
        /// The language of the text. Then words that are spelled wrong are marked, and a right click has suggestions.
        /// Not for tables.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        spelling: Option<Language>,
        /// Only the OS sets it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        seen: Option<Box<Seen>>,
    },
    /// A live part of another app, such as a conversation in Mail. The app only says which one: the OS puts the
    /// widgets of that app in its place, so no renderer ever gets this one. See `os-engine/src/desktop/parts.rs`.
    Part {
        id: String,
        /// The app that it is from, such as `mail`.
        app: String,
        /// Which of the app's parts, see [`crate::App::parts`]. Empty for an app that has only one.
        #[serde(default, skip_serializing_if = "String::is_empty")]
        part: String,
        /// What it shows, in the words of that app: a search such as `from:ana contract`.
        show: String,
    },
    /// A conversation. It shows the end until somebody scrolls up. A click on a name sends
    /// `{ "who": "ana" }`, and one on an address `{ "link": "https://a.example" }`.
    ChatLog {
        id: String,
        lines: Vec<ChatLine>,
    },

    // Only the OS may create this one. See `contains_os_only`.
    /// The question a person must answer before something destructive happens.
    Permission {
        /// Needed for the answer. Guests on other computers get an empty one: they see that
        /// somebody is being asked, and have no buttons.
        id: String,
        /// Who asks, written like [`Actor`].
        actor: String,
        /// The [`crate::Run`] that it is a part of, or empty.
        #[serde(default, skip_serializing_if = "String::is_empty")]
        run: String,
        /// The whole question as a sentence, such as `The agent wants to delete a.txt`.
        action: String,
        /// Why it asks although its mode is Auto or YOLO, in a sentence. Usually empty.
        #[serde(default, skip_serializing_if = "String::is_empty")]
        because: String,
        detail: String,
        /// Its own words for yes and no, when `Allow once` and `Deny` don't fit.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        words: Option<Box<AnswerWords>>,
        /// The third answer, such as `Always for this file`: `os.permit` with `"always": true`.
        /// Empty when a yes only counts once.
        #[serde(default)]
        lasting: String,
        /// Another answer for an agent that has read something that is not from the person, such as
        /// `Allow, and trust a.example here`: `os.permit` with `"trust": true`. Usually empty. It
        /// must never be the first choice.
        #[serde(default, skip_serializing_if = "String::is_empty")]
        trust: String,
        /// What changes in the files that this is about.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        diff: Vec<DiffLine>,
    },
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

/// Such as `Answer once` and `Don't answer`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AnswerWords {
    pub allow: String,
    pub deny: String,
}
