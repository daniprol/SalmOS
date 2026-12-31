//! Decides where everything is. Widget trees in, boxes out: pure arithmetic, no drawing.
//!
//! - [`size`]: how large a widget wants to be.
//! - [`flow`]: words, links and other widgets that go on in the next line.
//! - [`place`]: gives every widget its box.
//! - [`flush`]: the same for windows from edge to edge.
//! - [`window`], [`content`]: the title bar and the content of a window.
//! - [`grid`]: cells of equal size.
//! - [`feed`]: the rows of a long list, such as a mailbox.
//! - [`split`]: the two sides of a `SplitPane`, and the line between them.
//! - [`calendar`]: the days below a date field.
//! - [`rows`], [`text_area`], [`scroll`], [`slider`], [`popup`]: the clickable parts inside widgets.
//! - [`terminal`], [`terminal_rows`]: the rows of a terminal, its caret and its Fix button.
//! - [`chat_log`]: what people say to each other.
//! - [`preview`]: the picture and the name of a theme.
//! - [`tooltip`]: what a button does, next to it.
//! - [`taskbar`], [`agent_box`], [`talk`], [`card`], [`permission`], [`switcher`],
//!   [`shortcut_list`], [`notices`]: what only the OS shows.
//! - [`marks`], [`mark_card`]: what an agent did, and what there is to say about it.
//! - [`key_caps`]: the keys of a shortcut.
//! - [`icons`]: the icons on the desktop and in the dock, and what the mouse carries.
//! - [`screen`]: the whole desktop.

mod agent_box;
pub mod calendar;
mod card;
pub mod chat_log;
mod content;
pub mod diff;
pub mod document;
pub mod feed;
mod fit;
pub mod flow;
mod flush;
mod grid;
mod icons;
pub mod key_caps;
mod mark_card;
mod marks;
mod notices;
mod permission;
mod place;
pub mod popup;
pub mod preview;
pub mod rows;
mod screen;
pub mod scroll;
mod shortcut_list;
mod size;
pub mod slider;
pub mod split;
mod switcher;
mod talk;
mod taskbar;
mod terminal;
mod terminal_rows;
pub mod text_area;
mod tooltip;
pub mod window;

use std::borrow::Cow;
use std::ops::Range;

use os_core::UiNode;
use os_look::Theme;

pub use agent_box::{BoxPart, TalkPart};
pub use calendar::{CalendarPart, STEPS};
pub use card::CARD_DETAIL;
pub use chat_log::{ChatPart, ChatRow, ChatTarget};
pub use diff::DiffPart;
pub use document::{
    DocumentPart, DocumentPlace, DocumentRow, DocumentState, DocumentView, HANDLE, LEAST_W, Sheet,
    column_count, line_count,
};
pub use feed::{FeedPart, FeedPlace, FeedSpot};
pub use flow::Fragment;
pub use icons::{CarriedPart, is_icon_of};
pub use mark_card::{MarkCard, file_name};
pub use marks::{MarkBox, MarkShape, joined, placed_at};
pub use notices::{DISMISS, NoticePart};
pub use permission::{ALLOW, ALWAYS, DENY, PERMISSION_DETAIL};
pub use popup::Popup;
pub use rows::RowsPart;
pub use screen::{CHANGED_MARK, ScreenLayout, layout_desktop};
pub use scroll::ScrollArea;
pub use shortcut_list::{ListRow, ShortcutList};
pub use size::{
    TabsPart, bar_height, chart_of, date_words, error_padding, group_inside, label_width,
    line_height, natural_size, numbers_of, row_height, text_font, tone_look,
};
pub use slider::SliderPart;
pub use split::SplitPart;
pub use switcher::{SwitcherPart, Tile};
pub use taskbar::{is_window_button, window_of_button, work_area};
pub use terminal::TerminalPart;
pub use terminal_rows::TerminalRow;
pub use text_area::TextArea;
pub use tooltip::Tooltip;
pub use window::{WindowPart, sign_height};

use super::rect::Rect;
use super::view_state::ViewState;
use place::{Inside, Placer};

/// A widget and the box it got.
#[derive(Debug, Clone, PartialEq)]
pub struct Placed<'a> {
    /// Borrowed from the desktop, except for what the OS writes: the Ask button, the agent box and
    /// the permission question.
    pub node: Cow<'a, UiNode>,
    pub rect: Rect,
    /// The part of the screen where this widget shows. A scrolled widget can be outside of it.
    pub clip: Rect,
    /// Empty for the taskbar and the desktop icons.
    pub window: &'a str,
    pub surface: Surface,
    pub parts: Parts,
}

/// What a widget sits on, which decides the color of its text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Surface {
    Desktop,
    Face,
    MenuBar,
    /// Inside a `Scroll`.
    Field,
    /// The ground of a window from edge to edge. Lists and pages on it have no box.
    Page,
    /// Beside a page, for the list that leads to it.
    Side,
    /// The buttons at the top of a window.
    Tools,
    /// The bubble behind what the person said in the agent box.
    Said,
    /// A question in the agent box.
    Card,
}

/// The parts of a window that go from its left edge to the right one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Strip {
    /// The buttons below the title.
    Tools,
    /// The line at the bottom that says how things are.
    Status,
}

/// The boxes inside a widget that are drawn or clicked on their own.
#[derive(Debug, Clone, PartialEq)]
pub enum Parts {
    None,
    Window(WindowPart),
    /// A `Row` that is a menu bar, or the taskbar.
    MenuBar,
    /// The lines of a `Text`, as byte ranges.
    Lines(Vec<Range<usize>>),
    /// The mark behind the title of an app that an agent changed. Its star is here, and its box is the whole label.
    TitleMark(Rect),
    /// The clock of the bar.
    Clock,
    /// The Ask button, with the keys on it.
    Ask(String),
    /// The pieces of a `Link`, or of a `Text` in a `Flow`: at least one for each line it is on.
    Fragments(Vec<Fragment>),
    Scroll(ScrollArea),
    /// `List` and `Table`.
    Rows(RowsPart),
    Feed(FeedPart),
    Document(DocumentPart),
    /// One box per radio option.
    Options(Vec<Rect>),
    Tabs(TabsPart),
    /// The place for the lines or bars of a chart, without its names and labels.
    Chart(Rect),
    TextArea(TextArea),
    Terminal(TerminalPart),
    ChatLog(ChatPart),
    Slider(SliderPart),
    Diff(DiffPart),
    /// The two sides of a `SplitPane`.
    Split(SplitPart),
    Strip(Strip),
    /// The paper behind lists and texts that have no box. Its node is what they are in.
    Page,
    /// The quiet ground around a photo, so that its edges can be seen.
    Around,
    /// The ground of the dock, and what is on it.
    Dock,
    /// The menu at the start of the bar.
    Start,
    /// The name of the window in front, on a bar without window buttons.
    Front,
    /// The ground of the agent box.
    AgentBox(BoxPart),
    /// What an app tells the person.
    Notice(NoticePart),
}

// Most widgets are borrowed from the desktop, which lives longer than the picture. Some the OS makes
// while it lays out the picture, such as the clock: they would be gone when the function that made
// them ends. So what is placed for them holds a copy of the widget (`Cow::Owned`), and then it can
// stay with the rest of the picture.

/// Places one widget that the OS made for this picture, without what is in it.
fn add_own<'a>(node: &UiNode, rect: Rect, inside: Inside<'a>, parts: Parts) -> Placed<'a> {
    let Inside { window, clip, surface } = inside;
    Placed { node: Cow::Owned(node.clone()), rect, clip, window, surface, parts }
}

/// Places a widget that the OS made for this picture, and everything in it.
fn place_own<'a>(
    node: &UiNode,
    rect: Rect,
    inside: Inside<'a>,
    theme: &Theme,
    view: &ViewState,
) -> Vec<Placed<'a>> {
    let window = inside.window;
    let mut placer = Placer::new(theme, view);
    placer.place(node, rect, inside);
    let mut own = Vec::new();
    for Placed { node, rect, clip, surface, parts, .. } in placer.placed {
        own.push(Placed {
            node: Cow::Owned(node.into_owned()),
            rect,
            clip,
            window,
            surface,
            parts,
        });
    }
    own
}

impl Placed<'_> {
    /// The name of the widget on its window.
    pub fn id(&self) -> Option<&str> {
        self.node.id()
    }

    /// The scrolling part, if there is one and there is something to scroll.
    pub fn scroll_area(&self) -> Option<&ScrollArea> {
        match &self.parts {
            Parts::Window(part) => part.scroll.as_ref(),
            Parts::Scroll(area) => Some(area),
            Parts::Rows(rows) => rows.scroll.as_ref(),
            Parts::Feed(feed) => feed.scroll.as_ref(),
            Parts::Document(part) => part.scroll.as_ref(),
            Parts::TextArea(text) => text.scroll.as_ref(),
            Parts::Terminal(part) => part.scroll.as_ref(),
            Parts::ChatLog(part) => part.scroll.as_ref(),
            Parts::AgentBox(part) => part.scroll.as_ref(),
            _ => None,
        }
    }
}
