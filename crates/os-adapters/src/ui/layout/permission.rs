//! The one window that an app can't draw: the question that a person must answer.

use os_core::{ButtonKind, TextStyle, Theme, UiNode};

use super::content::window_height;
use super::place::{Inside, Placer};
use super::size::text_lines;
use super::text_area::editor_text_width;
use super::{Placed, Surface, owned};
use crate::ui::rect::{Rect, centered};
use crate::ui::view_state::ViewState;

/// The widget ids inside the permission question. The window id is the id of the question.
pub const DENY: &str = "deny";
pub const ALLOW: &str = "allow";
/// A yes that counts for more than this one time.
pub const ALWAYS: &str = "always";
pub const PERMISSION_DETAIL: &str = "detail";

const PERMISSION_W: i32 = 250;

/// The separator at the top keeps the place of the hazard band. The detail, for example a long
/// command, is shown in full or scrolls. A question without an id is for somebody at another
/// computer, so it has no buttons.
pub fn permission<'a>(
    question: &'a UiNode,
    theme: &Theme,
    view: &ViewState,
    screen: Rect,
) -> Vec<Placed<'a>> {
    let UiNode::Permission { id, action, detail, lasting, .. } = question else {
        return Vec::new();
    };
    let w = PERMISSION_W.min(screen.w - 14);
    let inner_w = w - (i32::from(theme.border) + i32::from(theme.pad)) * 2;
    let text_w = editor_text_width(inner_w, theme);
    let detail_lines = text_lines(theme, detail, TextStyle::Normal, text_w).len();
    let mut children = vec![UiNode::Separator, UiNode::text(action.clone(), TextStyle::Normal)];
    if !detail.is_empty() {
        let mut shown = UiNode::input(PERMISSION_DETAIL, detail, "");
        if let UiNode::Input { rows, .. } = &mut shown {
            *rows = detail_lines.min(1000) as u16;
        }
        children.push(shown);
    }
    if id.is_empty() {
        let note = "The person at that computer is being asked.";
        children.push(UiNode::text(note, TextStyle::Dim));
    } else {
        let deny = UiNode::button(DENY, "Deny", ButtonKind::Primary);
        let allow = UiNode::button(ALLOW, "Allow once", ButtonKind::Normal);
        children.push(UiNode::Row { gap: None, children: vec![deny, allow] });
        if !lasting.is_empty() {
            children.push(UiNode::button(ALWAYS, lasting, ButtonKind::Normal));
        }
        children.push(UiNode::text("Only a person can answer this.", TextStyle::Dim));
    }
    let mut node = UiNode::window("Permission needed", children);
    if let UiNode::Window { id: window_id, modal, .. } = &mut node {
        (*window_id, *modal) = (id.clone(), true);
    }
    let h = window_height(&node, w, theme).min((screen.h - 8).max(1));
    let rect = Rect::new(centered(screen.w, w), centered(screen.h, h).max(4), w, h);
    let mut placer = Placer::new(theme, view);
    let inside = Inside { window: id, clip: screen, surface: Surface::Face };
    placer.place_window(&node, rect, inside, true);
    placer.placed.into_iter().map(|placed| owned(placed, id)).collect()
}
