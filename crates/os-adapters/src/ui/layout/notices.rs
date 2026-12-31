//! Where the notices of apps go: above each other in the corner at the bottom right, the newest
//! one lowest. The app in front has none, because the person sees it already.

use std::borrow::Cow;

use os_core::{ButtonKind, Desktop, IconName, Notice, TextStyle, Tone, UiNode, tr};
use os_look::Theme;
use os_look::text::shorten;

use super::size::{line_height, natural_size, text_lines};
use super::{Parts, Placed, Surface};
use crate::ui::rect::{Rect, px};

/// Sends the notice of a window away.
pub const DISMISS: &str = "os.dismiss_notice";
const WIDTH: f32 = 340.0;
const ICON: f32 = 32.0;
const PAD: i32 = 12;
/// To the edge of the screen, and between two notices.
const GAP: i32 = 10;
/// More would cover what the person works on. The taskbar has a sign for all of them.
const MOST: usize = 3;
const MAX_LINES: usize = 2;

/// What is drawn on a notice.
#[derive(Debug, Clone, PartialEq)]
pub struct NoticePart {
    pub icon: IconName,
    pub picture: Rect,
    pub app: (Rect, String),
    pub title: (Rect, String),
    pub text: Vec<(Rect, String)>,
}

/// Two boxes for each notice: the ground, which leads to the app, and the button that sends it away.
pub fn notices<'a>(desktop: &'a Desktop, theme: &Theme, area: Rect) -> Vec<Placed<'a>> {
    let front = desktop.focused.as_deref();
    let waiting = desktop.notices.iter().rev().filter(|it| Some(&*it.window) != front);
    let mut placed = Vec::new();
    let mut bottom = area.bottom() - GAP;
    for notice in waiting.take(MOST) {
        let (part, h) = part_of(notice, theme, area, bottom);
        let ground = Rect::new(left(theme, area), bottom - h, width(theme, area), h);
        if ground.y < area.y {
            break;
        }
        let close = UiNode::Button {
            id: DISMISS.into(),
            label: String::new(),
            kind: ButtonKind::Plain,
            disabled: false,
            icon: Some(IconName::Close),
            tip: tr("Dismiss").into(),
            active: false,
            tone: Tone::Neutral,
        };
        let size = natural_size(&close, ground.w, theme);
        let corner = Rect::new(ground.right() - size.w - 4, ground.y + 4, size.w, size.h);
        let open = UiNode::button("os.focus", &notice.title, ButtonKind::Plain);
        let mut place = |node, rect, parts| {
            let node = Cow::Owned(node);
            let (window, surface) = (&*notice.window, Surface::Face);
            placed.push(Placed { node, rect, clip: area, window, surface, parts });
        };
        place(open, ground, Parts::Notice(part));
        place(close, corner, Parts::None);
        bottom = ground.y - GAP;
    }
    placed
}

fn width(theme: &Theme, area: Rect) -> i32 {
    px(WIDTH * theme.sizes.text.max(1.0)).min(area.w - GAP * 2)
}

fn left(theme: &Theme, area: Rect) -> i32 {
    area.right() - GAP - width(theme, area)
}

/// The lines from the top, and how high the notice is with them.
fn part_of(notice: &Notice, theme: &Theme, area: Rect, bottom: i32) -> (NoticePart, i32) {
    let icon = px(theme.square(ICON));
    let (x, right) = (left(theme, area) + PAD, left(theme, area) + width(theme, area) - PAD);
    let text_x = x + icon + PAD;
    let text_w = right - text_x;
    let mut y = PAD;
    let mut line = |style, text: &str, w: i32| {
        let h = line_height(theme, style);
        y += h;
        (Rect::new(text_x, y - h, w, h), text.to_string())
    };
    let app = line(TextStyle::Dim, &notice.app, text_w - px(theme.tool_size()));
    let title = line(TextStyle::Strong, &notice.title, text_w);
    let rows = text_lines(theme, &notice.text, TextStyle::Normal, text_w);
    let rows = if notice.text.is_empty() { Vec::new() } else { rows };
    let mut text = Vec::new();
    for (index, row) in rows.iter().take(MAX_LINES).enumerate() {
        let is_cut = index + 1 == MAX_LINES && rows.len() > MAX_LINES;
        // The rest of the text is wider than the line, so it ends with a sign that there is more.
        let words = if is_cut { &notice.text[row.start..] } else { &notice.text[row.clone()] };
        let words = shorten(words, theme.body, text_w as f32);
        text.push(line(TextStyle::Normal, words.trim_end(), text_w));
    }
    let h = (y + PAD).max(icon + PAD * 2);
    let down = |(rect, words): (Rect, String)| (Rect { y: rect.y + bottom - h, ..rect }, words);
    let part = NoticePart {
        icon: notice.icon,
        picture: Rect::new(x, bottom - h + PAD, icon, icon),
        app: down(app),
        title: down(title),
        text: text.into_iter().map(down).collect(),
    };
    (part, h)
}
