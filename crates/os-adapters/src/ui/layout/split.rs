//! The two sides of a `SplitPane`. The line between them can be dragged, and stays where a person left it on
//! this screen.

use os_core::UiNode;
use os_look::Theme;

use super::fit::split_gap;
use super::place::Placer;
use crate::ui::rect::{Rect, px};
use crate::ui::view_state::WidgetKey;

/// The mouse catches the line from a little beside it.
const GRAB: i32 = 3;
/// Neither side gets narrower than this.
const LEAST: f32 = 72.0;

#[derive(Debug, Clone, PartialEq)]
pub struct SplitPart {
    /// The id of the widget, or its number in the window.
    pub name: String,
    pub line: Rect,
    /// What the app says about the share of the left side.
    pub declared: f32,
    /// The width of the left side, and what it would be at a share of 1.
    pub left: i32,
    room: i32,
    least: i32,
    /// The left side is a list that leads to what is on the right, and has a ground of its own.
    pub side: Option<Rect>,
}

impl SplitPart {
    /// Whether the mouse can take the line here.
    pub fn is_on_line(&self, x: i32, y: i32) -> bool {
        self.line.contains(self.line.x, y) && (x - self.line.x).abs() <= GRAB
    }

    /// The share of a left side that is so wide, or as wide as it can be.
    pub fn share_of(&self, left: i32) -> f32 {
        let least = self.least.min(self.room / 2);
        let left = left.clamp(least, self.room - least);
        // Three digits are enough for a screen, and look better in the state of an app.
        (left as f32 / self.room.max(1) as f32 * 1000.0).round() / 1000.0
    }
}

/// What a person did with the line of a `SplitPane`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Moved {
    /// What the app said then. When it says something else, that counts.
    pub declared: f32,
    pub share: f32,
}

/// The share of the left side, and whether a person or the app chose it for this width.
#[derive(Debug, Clone, PartialEq)]
pub struct Share {
    pub name: String,
    pub share: f32,
    pub is_chosen: bool,
}

impl Placer<'_, '_> {
    /// The share that the left side of the next `SplitPane` has on this screen.
    pub fn share_of(&mut self, pane: &UiNode, window: &str) -> Share {
        let UiNode::SplitPane { id, ratio, .. } = pane else { return Share::of("", 0.5, false) };
        self.panes += 1;
        let name = if id.is_empty() { format!("os.pane:{}", self.panes) } else { id.clone() };
        let moved = self.view.panes.get(&WidgetKey::new(window, &*name));
        match moved.filter(|moved| [moved.declared, moved.share].contains(ratio)) {
            Some(moved) => Share::of(&name, moved.share, true),
            // An app that hears about each move decides about the width itself.
            None => Share::of(&name, *ratio, !id.is_empty()),
        }
    }
}

impl Share {
    fn of(name: &str, share: f32, is_chosen: bool) -> Share {
        Share { name: name.into(), share, is_chosen }
    }

    /// `room`: the width of the left side at a share of 1.
    pub fn part(
        self,
        declared: f32,
        line: Rect,
        (left, room): (i32, i32),
        theme: &Theme,
    ) -> SplitPart {
        let least = px(theme.text_size(LEAST));
        SplitPart { name: self.name, line, declared, left, room, least, side: None }
    }
}

/// The room that both sides share, when there is a gap between them.
pub fn shared_room(width: i32, theme: &Theme) -> i32 {
    (width - split_gap(theme)).max(0)
}
