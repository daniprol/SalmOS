//! Decides where everything is. Widget trees in, boxes out: pure arithmetic, no drawing.
//!
//! - [`size`]: how large a widget wants to be.
//! - [`flow`]: words, links and other widgets that go on in the next line.
//! - [`place`]: gives every widget its box.
//! - [`window`]: the title bar and the content of a window.
//! - [`rows`], [`text_area`], [`scroll`], [`slider`], [`popup`]: the clickable parts inside widgets.
//! - [`screen`]: the whole desktop.

mod fit;
pub mod flow;
mod place;
pub mod popup;
pub mod rows;
mod screen;
pub mod scroll;
mod size;
pub mod slider;
pub mod text_area;
pub mod window;

use std::borrow::Cow;
use std::ops::Range;

use os_core::UiNode;

pub use flow::Fragment;
pub use place::{magic_bar_boxes, magic_bar_key};
pub use popup::Popup;
pub use rows::RowsPart;
pub use screen::{ALLOW, DENY, PERMISSION_DETAIL, ScreenLayout, layout_desktop};
pub use scroll::ScrollArea;
pub use size::{bar_height, key_face, line_height, tab_height, tab_key_width, text_look};
pub use slider::SliderPart;
pub use text_area::TextArea;
pub use window::{TitleButton, WindowPart};

use super::rect::Rect;

/// A widget and the box it got.
#[derive(Debug, Clone, PartialEq)]
pub struct Placed<'a> {
    /// Borrowed from the desktop, except in the permission question, which the OS writes.
    pub node: Cow<'a, UiNode>,
    pub rect: Rect,
    /// The part of the screen where this widget shows. A scrolled widget can be outside of it.
    pub clip: Rect,
    /// Empty for the menu bar and the desktop icons.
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
}

/// The boxes inside a widget that are drawn or clicked on their own.
#[derive(Debug, Clone, PartialEq)]
pub enum Parts {
    None,
    Window(WindowPart),
    /// A `Row` that is a menu bar.
    MenuBar,
    /// The lines of a `Text`, as byte ranges.
    Lines(Vec<Range<usize>>),
    /// The pieces of a `Link`, or of a `Text` in a `Flow`: at least one for each line it is on.
    Fragments(Vec<Fragment>),
    Scroll(ScrollArea),
    /// `List` and `Table`.
    Rows(RowsPart),
    /// One box per tab or radio option.
    Options(Vec<Rect>),
    /// `Input` and `MagicBar`.
    TextArea(TextArea),
    Slider(SliderPart),
    /// The dividing line of a `SplitPane`.
    Divider(Rect),
}

impl Placed<'_> {
    /// The name of the widget on its window. The magic bar has one too.
    pub fn id(&self) -> Option<&str> {
        match &*self.node {
            UiNode::MagicBar { .. } => Some(super::view_state::MAGIC_BAR),
            node => node.id(),
        }
    }

    /// The scrolling part, if there is one and there is something to scroll.
    pub fn scroll_area(&self) -> Option<&ScrollArea> {
        match &self.parts {
            Parts::Window(part) => part.scroll.as_ref(),
            Parts::Scroll(area) => Some(area),
            Parts::Rows(rows) => rows.scroll.as_ref(),
            Parts::TextArea(text) => text.scroll.as_ref(),
            _ => None,
        }
    }
}
