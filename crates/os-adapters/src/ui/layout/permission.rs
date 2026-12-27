//! The one window that an app can't draw: the question that a person must answer.

use os_core::{ButtonKind, IconName, TextStyle, UiNode, tr};
use os_look::Theme;

use super::diff::DiffPart;
use super::place::{Inside, Placer};
use super::size::{line_height, natural_size, text_lines};
use super::text_area::{Lettering, editor_text_width};
use super::window::WindowPart;
use super::{Parts, Placed, Surface, owned};
use crate::ui::card::yes_and_no;
use crate::ui::rect::{Rect, centered, px};
use crate::ui::view_state::ViewState;

/// The widget ids inside the permission question. The window id is the id of the question.
pub const DENY: &str = "deny";
pub const ALLOW: &str = "allow";
/// A yes that counts for more than this one time.
pub const ALWAYS: &str = "always";
pub const PERMISSION_DETAIL: &str = "detail";
pub const PERMISSION_DIFF: &str = "diff";

const PERMISSION_W: f32 = 460.0;
/// With changes to look at.
const REVIEW_W: f32 = 880.0;
const LEAST_REVIEW_H: i32 = 90;
/// Between the content and the edges, and between its parts.
const PAD: i32 = 18;
const GAP: i32 = 10;
const PICTURE: i32 = 40;
/// The stripes below the title.
const BAND_H: i32 = 8;
/// A longer detail scrolls.
const MAX_DETAIL_LINES: i32 = 12;

/// The separator at the top keeps the place of the stripes. The detail, for example a long command,
/// is shown in full or scrolls. A question without an id is for somebody at another computer, so
/// it has no buttons.
pub fn permission<'a>(
    question: &'a UiNode,
    theme: &Theme,
    view: &ViewState,
    screen: Rect,
) -> Vec<Placed<'a>> {
    let UiNode::Permission { id, action, because, detail, words, lasting, diff, .. } = question
    else {
        return Vec::new();
    };
    // What is in the window, with places that count from the corner of its content.
    let widest = if diff.is_empty() { PERMISSION_W } else { REVIEW_W };
    let w = px(widest * theme.sizes.text.max(1.0)).min(screen.w - 16);
    let content = WindowPart::new(Rect::new(0, 0, w, 1000), true, theme).content;
    let mut parts = vec![(UiNode::Separator, Rect::new(0, 0, content.w, BAND_H))];
    let mut y = BAND_H + PAD;
    let picture =
        UiNode::Icon { id: "picture".into(), name: IconName::Warning, label: String::new() };
    parts.push((picture, Rect::new(PAD, y, PICTURE, PICTURE)));
    let x = PAD + PICTURE + 16;
    let room = content.w - x - PAD;
    let mut add_text = |text: &str, style, y: &mut i32| {
        let lines = text_lines(theme, text, style, room).len() as i32;
        let h = lines * line_height(theme, style);
        parts.push((UiNode::text(text, style), Rect::new(x, *y, room, h)));
        *y += h;
    };
    add_text(action, TextStyle::Strong, &mut y);
    if !because.is_empty() {
        add_text(because, TextStyle::Normal, &mut y);
    }
    let note = if id.is_empty() {
        tr("The person at that computer is being asked.")
    } else {
        tr("Only a person can answer this.")
    };
    add_text(note, TextStyle::Dim, &mut y);
    y = y.max(BAND_H + PAD + PICTURE) + GAP;
    let frame_h = 1000 - content.h;
    if !detail.is_empty() {
        // It gets the space that the frame and the buttons below it leave.
        let others = frame_h + y + PAD * 2 + px(theme.control_h) * 2 + GAP;
        let look = Lettering::in_box(theme, TextStyle::Normal);
        let max_lines = ((screen.h - others) / look.height(1)).clamp(2, MAX_DETAIL_LINES);
        let text_w = editor_text_width(room, theme);
        let lines = text_lines(theme, detail, TextStyle::Normal, text_w).len() as i32;
        let mut shown = UiNode::input(PERMISSION_DETAIL, detail, "");
        if let UiNode::Input { rows, .. } = &mut shown {
            *rows = lines.clamp(2, max_lines) as u16;
        }
        let h = look.height(lines.min(max_lines));
        parts.push((shown, Rect::new(x, y, room, h)));
        y += h;
    }
    if !diff.is_empty() {
        let others = frame_h + y + PAD * 3 + px(theme.control_h) * 2 + GAP;
        let review_w = content.w - PAD * 2;
        let scroll = UiNode::Scroll {
            id: PERMISSION_DIFF.into(),
            follow: false,
            children: vec![UiNode::Diff { lines: diff.clone() }],
        };
        // A border and the bar are around the lines.
        let inner_w = review_w - 4 - px(theme.scroll_w);
        let lines_h = DiffPart::new(diff, inner_w, theme).height() + 4;
        let h = lines_h.min(screen.h - 16 - others).max(LEAST_REVIEW_H.min(lines_h));
        y += if detail.is_empty() { 0 } else { GAP };
        parts.push((scroll, Rect::new(PAD, y, review_w, h)));
        y += h;
    }
    if !id.is_empty() {
        let (allow, deny) = yes_and_no(words);
        let mut buttons = vec![
            UiNode::button(DENY, deny, ButtonKind::Primary),
            UiNode::button(ALLOW, allow, ButtonKind::Normal),
        ];
        if !lasting.is_empty() {
            buttons.push(UiNode::button(ALWAYS, lasting, ButtonKind::Normal));
        }
        y = answers(&mut parts, buttons, Rect::new(PAD, y + PAD, content.w - PAD * 2, 0), theme);
    }
    y += PAD - 4;

    // Moved to the middle of the screen, and cut when the screen is too small.
    let h = (y + frame_h).min((screen.h - 8).max(1));
    let rect = Rect::new(centered(screen.w, w), centered(screen.h, h).max(4), w, h);
    let frame = WindowPart::new(rect, true, theme);
    let inside = Inside { window: id, clip: frame.content, surface: Surface::Face };
    let mut window = UiNode::window(tr("Permission needed"), Vec::new());
    if let UiNode::Window { id: window_id, modal, .. } = &mut window {
        (*window_id, *modal) = (id.clone(), true);
    }
    let corner = (frame.content.x, frame.content.y);
    let mut frame_placer = Placer::new(theme, view);
    frame_placer.add(&window, rect, Inside { clip: screen, ..inside }, Parts::Window(frame));
    let mut placed: Vec<_> = frame_placer.placed.into_iter().map(|it| owned(it, id)).collect();
    for (node, rect) in parts {
        let mut placer = Placer::new(theme, view);
        let moved = Rect { x: rect.x + corner.0, y: rect.y + corner.1, ..rect };
        placer.place(&node, moved, inside);
        placed.extend(placer.placed.into_iter().map(|it| owned(it, id)));
    }
    placed
}

/// The buttons, from the right. When they don't fit, the last one is above the others. Returns where
/// they end.
pub(super) fn answers(
    parts: &mut Vec<(UiNode, Rect)>,
    mut buttons: Vec<UiNode>,
    row: Rect,
    theme: &Theme,
) -> i32 {
    let h = px(theme.control_h);
    let widths: Vec<i32> =
        buttons.iter().map(|button| natural_size(button, row.w, theme).w.min(row.w)).collect();
    let fits = widths.iter().sum::<i32>() + GAP * (widths.len() as i32 - 1) <= row.w;
    let long = if fits { None } else { buttons.pop() };
    let y = if long.is_some() { row.y + h + GAP } else { row.y };
    let mut right = row.right();
    for (button, w) in buttons.into_iter().zip(&widths) {
        right -= w;
        parts.push((button, Rect::new(right, y, *w, h)));
        right -= GAP;
    }
    // The keyboard comes to it last too, because it allows the most.
    if let (Some(long), Some(w)) = (long, widths.last()) {
        parts.push((long, Rect::new(row.right() - w, row.y, *w, h)));
    }
    y + h
}
