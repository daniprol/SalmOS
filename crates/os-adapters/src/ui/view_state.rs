//! What only this screen knows: hover, focus, scroll, caret and open menus. It is not in the
//! widget tree and never goes over the network. Event handling writes it, layout and drawing
//! read it.

use std::collections::{BTreeMap, HashMap};
use std::ops::Range;

use os_core::{Date, Found, Spot, Target};
use os_look::widgets::Act;

use super::context_menu::ContextMenu;
use super::layout::split::Moved;
use super::layout::{DocumentState, DocumentView, FeedPlace, FeedSpot};
use super::mode::Choosing;
use super::rect::Rect;

/// The widget id of the input in the agent box.
pub const BOX_INPUT: &str = "box.input";

/// How many results the agent box shows.
pub const MAX_FOUND: usize = 6;

/// The window id of the agent box and of the Ask button, and of messages to the whole desktop.
/// The box is not in the tree, because every screen has its own.
pub const DESKTOP: &str = "desktop";

/// The widget id of a window's content, when it is too tall for the window and scrolls.
pub const WINDOW_BODY: &str = "os.body";

/// The widget id of the Fix button, on a window or in a terminal.
pub const FIX: &str = "os.fix";

/// The offset of a `Scroll` or a `Terminal` that stays at its end when its content grows.
pub const SCROLL_END: i32 = i32::MAX;

/// Points at one widget on the screen.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub struct WidgetKey {
    /// Empty for the taskbar and the desktop icons. For the parts of the permission question it
    /// is the id of the question.
    pub window: String,
    pub widget: String,
}

impl WidgetKey {
    pub fn new(window: impl Into<String>, widget: impl Into<String>) -> Self {
        WidgetKey { window: window.into(), widget: widget.into() }
    }

    pub fn box_input() -> Self {
        WidgetKey::new(DESKTOP, BOX_INPUT)
    }

    pub fn is(&self, window: &str, widget: &str) -> bool {
        self.window == window && self.widget == widget
    }
}

/// Where typing goes in the focused input. Positions count characters, not bytes. Positions
/// after the end of the text mean the end.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Caret {
    pub position: usize,
    /// The other end of the selection. Equal to `position` when nothing is selected.
    pub anchor: usize,
    /// The wheel moved the text, so the caret may be out of view until the next key.
    pub scrolled_away: bool,
}

/// What is selected in a terminal: bytes of its whole text, from where the mouse went down to
/// where it is. What is selected in the line that is being typed is in the [`Caret`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Selected {
    pub key: WidgetKey,
    pub from: usize,
    pub to: usize,
}

/// What somebody types into a cell of a table. It goes into the document when they leave the cell.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypedCell {
    pub key: WidgetKey,
    pub at: Spot,
    pub text: String,
    /// The person began with a letter and not by opening the cell, so an arrow key leaves it.
    pub is_new: bool,
    /// The name of a cell in a formula that came from a click, and the cell. It ends with the next letter.
    pub pointed: Option<Pointed>,
}

/// A click on a cell put its name into a formula.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pointed {
    pub from: Spot,
    /// Where the name is, in letters.
    pub place: Range<usize>,
    /// The formula with it.
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct ViewState {
    pub hovered: Option<WidgetKey>,
    /// The row, tab or option of the hovered widget that is under the mouse.
    pub hovered_item: Option<usize>,
    /// The part of the hovered row of a feed.
    pub hovered_spot: Option<FeedSpot>,
    /// The quiet buttons in the row under the mouse.
    pub near: Vec<WidgetKey>,
    /// The title button under the mouse, with the id of its window.
    pub hovered_title: Option<(String, Act)>,
    /// The button that the mouse is holding down.
    pub pressed: Option<WidgetKey>,
    pub focus: Option<WidgetKey>,
    pub caret: Caret,
    /// What an input method, such as one for Japanese, has not finished. It is not in the text yet.
    pub composing: String,
    pub selected: Option<Selected>,
    /// How far each scrolling widget is scrolled, in pixels. Layout limits it to what exists.
    pub scroll: HashMap<WidgetKey, i32>,
    /// The same for each feed, as a row.
    pub feeds: HashMap<WidgetKey, FeedPlace>,
    pub documents: HashMap<WidgetKey, DocumentView>,
    /// The columns of tables that the person made wider or narrower.
    pub widths: HashMap<WidgetKey, BTreeMap<usize, i32>>,
    /// The cell of a table in which the person types.
    pub cell: Option<TypedCell>,
    /// The menu or select whose items are showing.
    pub open: Option<WidgetKey>,
    /// The highlighted item of the open menu or select.
    pub popup_item: Option<usize>,
    /// The day that the keyboard is on in the open calendar. At first that is the chosen one.
    pub day: Option<Date>,
    /// What the person types into the date field with the open calendar.
    pub typed_day: String,
    /// The menu after a right click.
    pub context: Option<ContextMenu>,
    /// The lines between two sides that the person moved.
    pub panes: HashMap<WidgetKey, Moved>,
    /// The place in a chart that the mouse is on.
    pub chart: Option<ChartSpot>,
    /// The cross under the mouse, on the tab with this number of the hovered widget.
    pub hovered_cross: Option<usize>,
    /// The line between two sides that the mouse is on or moves.
    pub hovered_line: Option<WidgetKey>,
    /// A slider that is being moved, and its value for now.
    pub sliding: Option<(WidgetKey, f64)>,
    pub agent_box: BoxState,
    /// The answers that the person has not seen, oldest first.
    pub unread: Vec<Unread>,
    /// The window switcher, while it is open.
    pub switcher: Option<Switcher>,
    /// The list of all shortcuts is open.
    pub shows_shortcuts: bool,
    /// The button that waits for new keys for a shortcut.
    pub recording: Option<WidgetKey>,
    /// SalmOS covers the whole screen of the computer.
    pub full_screen: bool,
    /// The widget that the next request is about, outlined in the agent's color.
    pub pointed: Option<WidgetKey>,
    /// Such as `18:42`. Empty where nobody looks at the time.
    pub clock: String,
    /// `None` where nobody looks at the calendar.
    pub today: Option<Date>,
    /// Where the turning sign is while the agent works, below `os_look::widgets::TURNS`.
    pub beat: u8,
    /// The button whose tip is showing.
    pub tip: Option<WidgetKey>,
    /// How strong the outlines around what an agent changed are, from 0 to 1, by the id of the window.
    pub outlined: BTreeMap<String, f32>,
    /// What the mouse carries now.
    pub carried: Option<Carried>,
    /// Files that the person holds over SalmOS, from the computer around it.
    pub held: Option<HeldFiles>,
    /// What the last paste of rows does, and how many there were. The mouse has the words of `held` beside it, and who
    /// only hears the screen gets these.
    pub pasted: Option<(u64, String)>,
    /// A window that is being dragged, and where it is for now.
    pub dragging: Option<(String, Rect)>,
}

/// A bar or a point under the mouse.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChartSpot {
    /// Where the chart is. Few of them have an id.
    pub chart: Rect,
    pub index: usize,
    pub at: (i32, i32),
}

/// Rows or an icon under the mouse, while its button is held down.
#[derive(Debug, Clone, PartialEq)]
pub struct Carried {
    /// Where the mouse is.
    pub at: (i32, i32),
    pub what: Cargo,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Cargo {
    Rows {
        from: WidgetKey,
        rows: Vec<usize>,
        /// The first cell of the row under the mouse when it started.
        label: String,
        /// The row that would take them.
        target: Option<(WidgetKey, usize)>,
    },
    /// An icon of the desktop or of the dock, by its id.
    Icon {
        id: String,
        /// From the corner of the icon to the mouse.
        hold: (i32, i32),
        /// Its new place among the icons.
        to: Option<usize>,
    },
}

/// Files from the computer around SalmOS, before the person lets go of them.
#[derive(Debug, Clone, PartialEq)]
pub struct HeldFiles {
    /// Where the mouse is. Not every computer says it meanwhile.
    pub at: Option<(i32, i32)>,
    /// What gets them. `None` when nothing can.
    pub target: Option<Target>,
    /// What will happen, in two lines.
    pub words: [String; 2],
}

/// The windows that the person chooses from while they hold down Ctrl or Alt.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Switcher {
    /// Their ids, the front one first.
    pub windows: Vec<String>,
    pub chosen: usize,
}

/// An answer that waits for the person.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unread {
    /// The id of the request.
    pub run: String,
    /// The id of the window that it is about, or of another conversation.
    pub window: String,
}

/// The agent box on this screen.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct BoxState {
    pub open: bool,
    /// The request that is being written.
    pub draft: String,
    /// The files that go along with it, by their paths in the workspace.
    pub files: Vec<String>,
    /// The person dropped the window, so the request is about the whole desktop.
    pub about_desktop: bool,
    /// The next click points at a widget.
    pub is_pointing: bool,
    /// The box shows the whole conversation about the window, not only the last answer.
    pub is_grown: bool,
    /// The id of the run whose answer is showing.
    pub answer: Option<String>,
    /// The person changes the mode of the conversation.
    pub choosing: Option<Choosing>,
    /// For each conversation in which the person chose it: how many copies of the files a request gets. 1 is
    /// work on a copy, more are as many attempts, and 0 is work on the person's files although a copy waits.
    pub copies: HashMap<String, usize>,
    /// For each conversation in which the person chose it: the id of the agent of others that does its requests.
    pub with: HashMap<String, String>,
    /// The id of the run that the person makes an app from. What they write is then what should be
    /// different each time.
    pub making: Option<String>,
    /// This screen can search. A guest's can't: the files are on another computer.
    pub can_search: bool,
    /// What the search found for the draft, best first, at most [`MAX_FOUND`].
    pub found: Vec<Found>,
    /// The result that Enter opens. `None` means that Enter asks the agent.
    pub picked: Option<usize>,
    /// Set while the box shows ideas, because the person asked for some on this screen.
    pub ideas: Option<IdeasHere>,
}

/// How the box shows the ideas of [`os_core::AgentStatus`].
#[derive(Debug, Clone, PartialEq, Default)]
pub struct IdeasHere {
    /// The number of the one that Enter chooses.
    pub picked: usize,
    /// What was selected in the window when the person asked.
    pub selected: Option<String>,
}

impl ViewState {
    pub fn is_focused(&self, window: &str, widget: &str) -> bool {
        is_key(&self.focus, window, widget)
    }

    /// The person writes in the agent box.
    pub fn is_asking(&self) -> bool {
        self.is_focused(DESKTOP, BOX_INPUT)
    }

    pub fn is_pressed(&self, window: &str, widget: &str) -> bool {
        is_key(&self.pressed, window, widget)
    }

    pub fn is_hovered(&self, window: &str, widget: &str) -> bool {
        is_key(&self.hovered, window, widget)
    }

    /// Whether a quiet button shows: the mouse is in its row, or the keyboard is on it.
    pub fn is_near(&self, window: &str, widget: &str) -> bool {
        self.is_focused(window, widget) || self.near.iter().any(|key| key.is(window, widget))
    }

    pub fn is_open(&self, window: &str, widget: &str) -> bool {
        is_key(&self.open, window, widget)
    }

    /// A menu or a select is open, or the menu after a right click.
    pub fn has_popup(&self) -> bool {
        self.open.is_some() || self.context.is_some()
    }

    pub fn scroll_offset(&self, window: &str, widget: &str) -> i32 {
        self.scroll.get(&WidgetKey::new(window, widget)).copied().unwrap_or(0)
    }

    pub fn feed_place(&self, window: &str, widget: &str) -> FeedPlace {
        self.feeds.get(&WidgetKey::new(window, widget)).copied().unwrap_or_default()
    }

    pub fn document(&self, window: &str, widget: &str) -> DocumentView {
        self.documents.get(&WidgetKey::new(window, widget)).copied().unwrap_or_default()
    }

    pub fn document_state(&self, window: &str, widget: &str) -> DocumentState<'_> {
        let cell = self.cell.as_ref().filter(|cell| cell.key.is(window, widget));
        DocumentState {
            view: self.document(window, widget),
            is_focused: self.is_focused(window, widget),
            typed: cell.map(|cell| (&*cell.text, self.caret)),
            widths: self.widths.get(&WidgetKey::new(window, widget)),
        }
    }
}

fn is_key(key: &Option<WidgetKey>, window: &str, widget: &str) -> bool {
    key.as_ref().is_some_and(|key| key.is(window, widget))
}
