//! Where the parts of the agent box go. It is above the taskbar in the middle of the screen, and
//! grows upwards.

use std::borrow::Cow;

use os_core::{ButtonKind, Desktop, IconName, TextStyle, Theme, UiNode};

use super::place::{Inside, Placer};
use super::scroll::ScrollArea;
use super::size::{key_face, line_height, natural_size, text_lines};
use super::text_area::{TextArea, editor_text_width};
use super::{Parts, Placed, Surface};
use crate::ui::agent_box::{ANSWER, CLOSE_ANSWER, POINT, STOP, content};
use crate::ui::font::{shorten, text_width};
use crate::ui::rect::{Rect, centered};
use crate::ui::themes::is_smooth;
use crate::ui::view_state::{BOX_INPUT, DESKTOP, ViewState};

const WIDTH: i32 = 400;
/// The distance to the taskbar and to the edges of the screen.
const MARGIN: i32 = 8;
const GAP: i32 = 6;
const CHIP_H: i32 = 20;
/// Before the text, for the spark.
const INDENT: i32 = 14;
const TOOL_W: i32 = 20;
const MAX_ANSWER_LINES: i32 = 8;
const MAX_INPUT_LINES: usize = 4;

/// What is drawn on the ground of the box, below its widgets.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct BoxPart {
    /// The corners of the sparks before the answer and the work, and whether the task failed.
    pub sparks: Vec<(i32, i32, bool)>,
    /// The line below the answer.
    pub line: Option<Rect>,
    /// When the answer is too long.
    pub scroll: Option<ScrollArea>,
    /// The sunken box of the input, and the `Enter` key in it.
    pub input: Option<(Rect, Rect)>,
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
    let pad = if is_smooth(theme) { 9 } else { 7 };
    let w = WIDTH.min(screen.w - 12);
    let inner = w - pad * 2;
    let mut rows = Rows::default();

    if let Some(answer) = &content.answer {
        answer_rows(&mut rows, answer, inner, theme, view);
    }
    if let Some(work) = &content.work {
        let dots = ".".repeat(1 + usize::from(view.beat) % 3);
        let stop = UiNode::button(STOP, "Stop", ButtonKind::Plain);
        let stop_w = natural_size(&stop, inner, theme).w;
        let line = shorten(theme.body_font.into(), work, inner - INDENT - stop_w - 16) + &*dots;
        rows.part.sparks.push((1, rows.y + 6, false));
        let text = Rect::new(INDENT, rows.y + 6, inner - INDENT - stop_w, line_height(theme));
        rows.put(UiNode::text(line, TextStyle::Normal), text);
        rows.put(stop, Rect::new(inner - stop_w, rows.y, stop_w, CHIP_H));
        rows.y += CHIP_H + 2;
    }
    if let Some((notice, button)) = content.notice {
        let button_w = button.as_ref().map_or(0, |button| natural_size(button, inner, theme).w);
        let h = i32::from(theme.control_h);
        let text = Rect::new(INDENT, rows.y + centered(h, 8), inner - INDENT - button_w, 12);
        rows.part.sparks.push((1, rows.y + centered(h, 7), false));
        rows.put(UiNode::text(notice, TextStyle::Normal), text);
        let place = Rect::new(inner - button_w, rows.y, button_w, h);
        button.into_iter().for_each(|button| rows.put(button, place));
        rows.y += h;
    } else {
        ask_rows(&mut rows, content.chips, content.hint, inner, theme, view);
        if let Some(suggestion) = content.suggestion {
            let size = natural_size(&suggestion, inner, theme);
            rows.y += GAP;
            rows.put(suggestion, Rect::new(0, rows.y, size.w.min(inner), size.h));
            rows.y += size.h;
        }
    }

    let h = (rows.y + pad * 2).min(area.h - MARGIN);
    let ground = Rect::new(centered(screen.w, w), area.bottom() - MARGIN - h, w, h);
    place(rows, ground, pad, screen, theme, view)
}

fn answer_rows(
    rows: &mut Rows,
    answer: &crate::ui::agent_box::Answer,
    inner: i32,
    theme: &Theme,
    view: &ViewState,
) {
    let line_h = line_height(theme);
    let text_w = inner - INDENT - TOOL_W - 6;
    let node = UiNode::text(answer.text.clone(), TextStyle::Normal);
    let lines = text_lines(theme, &answer.text, TextStyle::Normal, text_w).len();
    let content_h = lines as i32 * line_h;
    let shown_h = content_h.min(MAX_ANSWER_LINES * line_h);
    let shown = Rect::new(INDENT, 0, text_w + 6, shown_h);
    let mut offset = 0;
    if content_h > shown_h {
        let bar_w = i32::from(theme.scrollbar.w);
        let bar = Rect::new(inner - bar_w, TOOL_W, bar_w, shown_h - TOOL_W);
        let wanted = view.scroll_offset(DESKTOP, ANSWER);
        let scroll = ScrollArea::new(shown, bar, content_h, shown_h, wanted, theme);
        offset = scroll.offset;
        rows.part.scroll = Some(scroll);
    }
    rows.part.sparks.push((1, 1, answer.failed));
    rows.widgets.push((node, Rect::new(INDENT, 1 - offset, text_w, content_h), Some(shown)));
    let close = UiNode::icon_button(CLOSE_ANSWER, IconName::Close, "Close the answer", true);
    rows.put(close, Rect::new(inner - TOOL_W + 2, -4, TOOL_W, TOOL_W - 2));

    rows.y = shown_h + 4;
    let buttons = answer.buttons(lines);
    let mut x = INDENT;
    let h = i32::from(theme.control_h);
    for button in &buttons {
        let button_w = natural_size(button, inner, theme).w;
        rows.put(button.clone(), Rect::new(x, rows.y, button_w, h));
        x += button_w + 5;
    }
    rows.y += if buttons.is_empty() { 0 } else { h + 5 };
    rows.part.line = Some(Rect::new(0, rows.y, inner, 1));
    rows.y += 7;
}

/// What the request is about, and the input.
fn ask_rows(
    rows: &mut Rows,
    chips: Vec<UiNode>,
    hint: String,
    inner: i32,
    theme: &Theme,
    view: &ViewState,
) {
    let mut x = 0;
    let room = inner - TOOL_W - 6;
    let most = room / chips.len().max(1) as i32 - 5;
    for chip in chips {
        let UiNode::Button { label, icon, kind, .. } = &chip else { continue };
        let ends = match (icon, kind) {
            (_, ButtonKind::Plain) => 14,
            (Some(_), _) => 42,
            (None, _) => 27,
        };
        let chip_w = (text_width(theme.body_font.into(), label) + ends).min(most);
        rows.put(chip, Rect::new(x, rows.y, chip_w, CHIP_H));
        x += chip_w + 5;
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

    let key_w = text_width(key_face(theme), "Enter") + if is_smooth(theme) { 6 } else { 5 };
    let text_w = inner - INDENT - key_w - 8;
    let lines = text_lines(
        theme,
        &view.agent_box.draft,
        TextStyle::Normal,
        editor_text_width(text_w, theme),
    );
    let lines = lines.len().clamp(1, MAX_INPUT_LINES);
    let least = i32::from(theme.control_h) + 4;
    let h = if lines > 1 { lines as i32 * line_height(theme) + 7 } else { least };
    let (key_h, sunken) = (12, Rect::new(0, rows.y, inner, h));
    let key = Rect::new(inner - 5 - key_w, rows.y + centered(h, key_h), key_w, key_h);
    rows.part.input = Some((sunken, key));
    let input = UiNode::Input {
        id: BOX_INPUT.into(),
        value: view.agent_box.draft.clone(),
        placeholder: hint,
        rows: lines as u16,
        plain: true,
        style: TextStyle::Normal,
    };
    rows.put(input, Rect::new(INDENT, rows.y, text_w, h));
    rows.y += h;
}

fn place<'a>(
    rows: Rows,
    ground: Rect,
    pad: i32,
    screen: Rect,
    theme: &Theme,
    view: &ViewState,
) -> Vec<Placed<'a>> {
    let (left, top) = (ground.x + pad, ground.y + pad);
    let moved = |rect: Rect| Rect { x: rect.x + left, y: rect.y + top, ..rect };
    let mut part = rows.part;
    part.sparks.iter_mut().for_each(|(x, y, _)| (*x, *y) = (*x + left, *y + top));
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
            let area = if *rows > 1 {
                let offset = view.scroll_offset(DESKTOP, BOX_INPUT);
                TextArea::editor(value, rect, offset, caret, theme)
            } else {
                TextArea::single_line(value, rect, rect.inset(2), caret, theme)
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
