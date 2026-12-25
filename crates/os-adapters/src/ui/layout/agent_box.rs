//! Where the parts of the agent box go. It is above the taskbar in the middle of the screen, and
//! grows upwards.

use std::borrow::Cow;

use os_core::{ButtonKind, Desktop, IconName, TextStyle, UiNode};
use os_look::Theme;
use os_look::text::shorten;

use super::place::{Inside, Placer};
use super::scroll::ScrollArea;
use super::size::{Size, line_height, natural_size, text_lines};
use super::text_area::{Lettering, TextArea};
use super::{Parts, Placed, Surface};
use crate::ui::agent_box::{ANSWER, BoxContent, CLOSE_ANSWER, POINT, RESUME, STOP, content};
use crate::ui::font::text_width;
use crate::ui::rect::{Rect, centered, px};
use crate::ui::view_state::{BOX_INPUT, DESKTOP, ViewState};

const WIDTH: i32 = 560;
/// Around everything in the box.
const PAD: i32 = 14;
/// The distance to the taskbar.
const MARGIN: i32 = 10;
const GAP: i32 = 8;
/// Before the text of an answer, for the spark.
const INDENT: i32 = 26;
const CHIP_H: i32 = 24;
/// How far the rows of the search go beyond the input at each side.
const ROWS_OUT: i32 = 8;
const TOOL_W: i32 = 24;
const MAX_ANSWER_LINES: i32 = 8;
const MAX_INPUT_LINES: usize = 4;

/// What is drawn on the ground of the box, below its widgets.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct BoxPart {
    /// The sparks before the answer and the work, and whether the task failed.
    pub sparks: Vec<(Rect, bool)>,
    /// The line below the answer.
    pub line: Option<Rect>,
    /// When the answer is too long.
    pub scroll: Option<ScrollArea>,
    /// The sunken box of the input, and the `Enter` key in it.
    pub input: Option<(Rect, Rect)>,
    /// What that key does, to go before it.
    pub enter: &'static str,
}

/// The rows of the box, collected from the top. The place of the box follows from their height.
#[derive(Default)]
struct Rows {
    widgets: Vec<(UiNode, Rect, Option<Rect>)>,
    part: BoxPart,
    y: i32,
}

impl Rows {
    fn put(&mut self, node: UiNode, rect: Rect) {
        self.widgets.push((node, rect, None));
    }

    /// In the middle of a line that starts at `y`.
    fn spark(&mut self, y: i32, line_h: i32, failed: bool) {
        self.part.sparks.push((Rect::new(0, y + centered(line_h, 16), 16, 16), failed));
    }
}

pub fn agent_box<'a>(
    desktop: &Desktop,
    theme: &Theme,
    view: &ViewState,
    screen: Rect,
    area: Rect,
) -> Vec<Placed<'a>> {
    if !view.agent_box.open {
        return Vec::new();
    }
    let content = content(desktop, view);
    let w = WIDTH.min(screen.w - 12);
    let inner = w - PAD * 2;
    let line_h = line_height(theme, TextStyle::Normal);
    let mut rows = Rows::default();

    if let Some(answer) = &content.answer {
        answer_rows(&mut rows, answer, inner, theme, view);
    }
    if let Some(work) = &content.work {
        let (dots, id, label) = if content.is_paused {
            (String::new(), RESUME, "Continue")
        } else {
            (".".repeat(1 + usize::from(view.beat) % 3), STOP, "Stop")
        };
        let stop = UiNode::button(id, label, ButtonKind::Plain);
        let Size { w: stop_w, h } = natural_size(&stop, inner, theme);
        let text_w = inner - INDENT - stop_w - GAP;
        let line = shorten(work, theme.body, (text_w - 16) as f32) + dots.as_str();
        rows.spark(rows.y, h, false);
        let text = Rect::new(INDENT, rows.y + centered(h, line_h), text_w, line_h);
        rows.put(UiNode::text(line, TextStyle::Normal), text);
        rows.put(stop, Rect::new(inner - stop_w, rows.y, stop_w, h));
        rows.y += h + 4;
    }
    if let Some((notice, button)) = content.notice {
        let button_w = button.as_ref().map_or(0, |button| natural_size(button, inner, theme).w);
        let h = px(theme.control_h);
        let text = Rect::new(
            INDENT,
            rows.y + centered(h, line_h),
            inner - INDENT - button_w - GAP,
            line_h,
        );
        rows.spark(rows.y, h, false);
        rows.put(UiNode::text(notice, TextStyle::Normal), text);
        let place = Rect::new(inner - button_w, rows.y, button_w, h);
        button.into_iter().for_each(|button| rows.put(button, place));
        rows.y += h;
    } else {
        found_rows(&mut rows, &content, inner, theme);
        ask_rows(&mut rows, &content, inner, theme, view);
        if let Some(suggestion) = content.suggestion {
            let size = natural_size(&suggestion, inner, theme);
            rows.y += GAP;
            rows.put(suggestion, Rect::new(0, rows.y, size.w.min(inner), size.h));
            rows.y += size.h;
        }
    }

    let h = (rows.y + PAD * 2).min(area.h - MARGIN);
    let ground = Rect::new(centered(screen.w, w), area.bottom() - MARGIN - h, w, h);
    place(rows, ground, screen, theme, view)
}

fn answer_rows(
    rows: &mut Rows,
    answer: &crate::ui::agent_box::Answer,
    inner: i32,
    theme: &Theme,
    view: &ViewState,
) {
    let line_h = line_height(theme, TextStyle::Normal);
    let text_w = inner - INDENT - TOOL_W - 12;
    let node = UiNode::text(answer.text.clone(), TextStyle::Normal);
    let lines = text_lines(theme, &answer.text, TextStyle::Normal, text_w).len();
    let content_h = lines as i32 * line_h;
    let shown_h = content_h.min(MAX_ANSWER_LINES * line_h);
    let shown = Rect::new(INDENT, 0, text_w + 6, shown_h);
    let mut offset = 0;
    if content_h > shown_h {
        let bar_w = px(theme.scroll_w);
        let bar = Rect::new(inner - bar_w, TOOL_W + 2, bar_w, shown_h - TOOL_W - 2);
        let wanted = view.scroll_offset(DESKTOP, ANSWER);
        let scroll = ScrollArea::new(shown, bar, content_h, shown_h, wanted, theme);
        offset = scroll.offset;
        rows.part.scroll = Some(scroll);
    }
    rows.spark(0, line_h, answer.failed);
    rows.widgets.push((node, Rect::new(INDENT, -offset, text_w, content_h), Some(shown)));
    let close = UiNode::icon_button(CLOSE_ANSWER, IconName::Close, "Close the answer", true);
    let close_y = centered(line_h, TOOL_W);
    rows.put(close, Rect::new(inner - TOOL_W + 4, close_y, TOOL_W, TOOL_W));

    rows.y = shown_h + GAP;
    let buttons = answer.buttons(lines);
    let mut x = INDENT;
    let h = px(theme.control_h.min(28.0));
    for button in &buttons {
        let button_w = natural_size(button, inner, theme).w;
        rows.put(button.clone(), Rect::new(x, rows.y, button_w, h));
        x += button_w + GAP;
    }
    rows.y += if buttons.is_empty() { 4 } else { h + 12 };
    rows.part.line = Some(line_from_edge_to_edge(rows.y, inner, theme));
    rows.y += 12;
}

/// The results of the search, best first, and the row that asks the agent. They reach a little
/// further than the input, so that their pictures are above its text.
fn found_rows(rows: &mut Rows, content: &BoxContent, inner: i32, theme: &Theme) {
    if content.rows.is_empty() {
        return;
    }
    let row_h = px(theme.menu_row_h()).clamp(24, 34);
    if content.work.is_none() {
        rows.y -= ROWS_OUT;
    }
    for row in &content.rows {
        rows.put(row.clone(), Rect::new(-ROWS_OUT, rows.y, inner + ROWS_OUT * 2, row_h));
        rows.y += row_h;
    }
    rows.y += GAP;
    rows.part.line = Some(line_from_edge_to_edge(rows.y, inner, theme));
    rows.y += 12;
}

fn line_from_edge_to_edge(y: i32, inner: i32, theme: &Theme) -> Rect {
    let edge = px(theme.agent_box.border.0.max(1.0));
    Rect::new(edge - PAD, y, inner + (PAD - edge) * 2, 1)
}

/// What the request is about, and the input.
fn ask_rows(rows: &mut Rows, content: &BoxContent, inner: i32, theme: &Theme, view: &ViewState) {
    if !content.chips.is_empty() {
        chips(rows, &content.chips, inner, theme, view);
    }

    let (key_w, key_h) = (px(theme.key_w("Enter")), px(theme.key_h()));
    let word_w = match content.enter {
        "" => 0,
        word => text_width(theme.small, word) + 6,
    };
    let text_w = inner - key_w - GAP - word_w;
    let look = Lettering::in_box(theme, TextStyle::Normal);
    let lines =
        text_lines(theme, &view.agent_box.draft, TextStyle::Normal, look.text_width(text_w));
    let lines = lines.len().clamp(1, MAX_INPUT_LINES);
    let least = px(theme.control_h.max(32.0)) + 4;
    let h = if lines > 1 { look.height(lines as i32) } else { least };
    let sunken = Rect::new(0, rows.y, inner, h);
    let key = Rect::new(inner - GAP - key_w, rows.y + centered(h, key_h), key_w, key_h);
    rows.part.input = Some((sunken, key));
    rows.part.enter = content.enter;
    let input = UiNode::Input {
        id: BOX_INPUT.into(),
        value: view.agent_box.draft.clone(),
        placeholder: content.hint.clone(),
        rows: lines as u16,
        plain: true,
        style: TextStyle::Normal,
        secret: false,
    };
    rows.put(input, Rect::new(0, rows.y, text_w, h));
    rows.y += h;
}

fn chips(rows: &mut Rows, chips: &[UiNode], inner: i32, theme: &Theme, view: &ViewState) {
    let mut x = 0;
    let room = inner - TOOL_W - 6;
    let most = room / chips.len().max(1) as i32 - 6;
    for chip in chips {
        let UiNode::Button { label, icon, kind, .. } = chip else { continue };
        let ends = match (icon, kind) {
            (_, ButtonKind::Plain) => 20,
            (Some(_), _) => 56,
            (None, _) => 38,
        };
        let chip_w = (text_width(theme.small, label) + ends).min(most);
        rows.put(chip.clone(), Rect::new(x, rows.y, chip_w, CHIP_H));
        x += chip_w + 6;
    }
    let point = UiNode::Button {
        id: POINT.into(),
        label: String::new(),
        kind: ButtonKind::Normal,
        disabled: false,
        icon: Some(IconName::Target),
        tip: "Point at something in a window".into(),
        active: view.agent_box.is_pointing,
    };
    rows.put(point, Rect::new(inner - TOOL_W, rows.y, TOOL_W, CHIP_H));
    rows.y += CHIP_H + GAP;
}

fn place<'a>(
    rows: Rows,
    ground: Rect,
    screen: Rect,
    theme: &Theme,
    view: &ViewState,
) -> Vec<Placed<'a>> {
    let (left, top) = (ground.x + PAD, ground.y + PAD);
    let moved = |rect: Rect| Rect { x: rect.x + left, y: rect.y + top, ..rect };
    let mut part = rows.part;
    part.sparks.iter_mut().for_each(|(spark, _)| *spark = moved(*spark));
    part.line = part.line.map(moved);
    part.input = part.input.map(|(input, key)| (moved(input), moved(key)));
    part.scroll = part.scroll.map(|scroll| ScrollArea {
        view: moved(scroll.view),
        bar: moved(scroll.bar),
        arrows: scroll.arrows.map(|(up, down)| (moved(up), moved(down))),
        run: moved(scroll.run),
        thumb: moved(scroll.thumb),
        ..scroll
    });
    let own = |node: UiNode, rect, clip, parts| Placed {
        node: Cow::Owned(node),
        rect,
        clip,
        window: DESKTOP,
        surface: Surface::Face,
        parts,
    };
    let column = UiNode::Column { gap: None, children: Vec::new() };
    let mut placed = vec![own(column, ground, screen, Parts::AgentBox(part))];
    for (node, rect, clip) in rows.widgets {
        let (rect, clip) = (moved(rect), clip.map_or(screen, moved).intersect(screen));
        if let UiNode::Input { value, rows, .. } = &node {
            let caret = view.is_asking().then_some(view.caret);
            let look = Lettering::in_box(theme, TextStyle::Normal);
            let area = if *rows > 1 {
                let offset = view.scroll_offset(DESKTOP, BOX_INPUT);
                TextArea::with_lines(value, rect, offset, caret, look, theme)
            } else {
                TextArea::with_one_line(value, rect, rect.inset(2), caret, look)
            };
            placed.push(own(node, rect, clip, Parts::TextArea(area)));
            continue;
        }
        let mut placer = Placer::new(theme, view);
        placer.place(&node, rect, Inside { window: DESKTOP, clip, surface: Surface::Face });
        placed.extend(placer.placed.into_iter().map(|it| super::owned(it, DESKTOP)));
    }
    placed
}
