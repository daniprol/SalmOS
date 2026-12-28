//! Where the parts of the agent box go. It is above the taskbar in the middle of the screen, and
//! grows upwards.

use std::borrow::Cow;

use os_core::ui::Stage;
use os_core::{ButtonKind, Desktop, IconName, TextStyle, Tone, UiNode, tr};
use os_look::Theme;
use os_look::text::shorten;
use os_look::widgets;

use super::card::card_rows;
use super::place::Inside;
use super::scroll::ScrollArea;
use super::size::{Size, line_height, natural_size, text_lines};
use super::talk::{answer_rows, talk_rows};
use super::taskbar::label_of;
use super::text_area::{Lettering, TextArea};
use super::{Parts, Placed, Surface};
use crate::ui::agent_box::{BoxContent, GROW, IDEAS, POINT, RESUME, STOP, WORK_STEPS, content};
use crate::ui::font::text_width;
use crate::ui::rect::{Rect, centered, px};
use crate::ui::view_state::{BOX_INPUT, DESKTOP, ViewState};

const WIDTH: f32 = 560.0;
/// Around everything in the box.
const PAD: i32 = 14;
/// The distance to the taskbar.
const MARGIN: i32 = 10;
pub(super) const GAP: i32 = 8;
/// How far the rows of the search go beyond the input at each side.
const ROWS_OUT: i32 = 8;
const MAX_INPUT_LINES: usize = 4;
/// How much of the screen a conversation takes at most, in percent.
const MAX_TALK: i32 = 56;
/// The buttons and the line below it.
const TALK_EDGE: i32 = 60;

/// Before the text of an answer, for the spark.
pub(super) fn indent(theme: &Theme) -> i32 {
    px(theme.small_icon()) + 10
}

/// The height of a chip and of a button beside it.
fn chip_height(theme: &Theme) -> i32 {
    px(theme.tall(24.0))
}

/// The side of a button with an icon.
pub(super) fn tool_side(theme: &Theme) -> i32 {
    px(theme.square(24.0))
}

/// The place of a sign at the start of a line.
pub(super) fn sign_at(x: i32, y: i32, line_h: i32, theme: &Theme) -> Rect {
    let side = px(theme.small_icon());
    Rect::new(x, y + centered(line_h, side), side, side)
}

/// What is drawn on the ground of the box, below its widgets.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct BoxPart {
    /// The sparks before an answer and a notice, and whether the task failed.
    pub sparks: Vec<(Rect, bool)>,
    /// Before the work that goes on.
    pub work: Option<(Rect, Stage)>,
    /// The ground of a question, and the sign on it.
    pub card: Option<(Rect, Rect, IconName)>,
    /// What scrolls with the conversation.
    pub talk: TalkPart,
    /// The line below the answer.
    pub line: Option<Rect>,
    /// When the answer or the conversation is too long.
    pub scroll: Option<ScrollArea>,
    /// The sunken box of the input, and the `Enter` key in it.
    pub input: Option<(Rect, Rect)>,
    /// What that key does, to go before it.
    pub enter: &'static str,
}

/// The grounds and signs in a conversation. Its texts are widgets of their own.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct TalkPart {
    pub clip: Rect,
    /// Behind what the person said.
    pub bubbles: Vec<Rect>,
    pub signs: Vec<(Rect, widgets::Stage)>,
}

/// The rows of the box, collected from the top. The place of the box follows from their height.
#[derive(Default)]
pub(super) struct Rows {
    pub widgets: Vec<Row>,
    pub part: BoxPart,
    pub y: i32,
}

pub(super) struct Row {
    pub node: UiNode,
    pub rect: Rect,
    /// Where it shows, when it scrolls.
    pub clip: Option<Rect>,
    pub surface: Surface,
}

impl Rows {
    pub fn put(&mut self, node: UiNode, rect: Rect) {
        self.widgets.push(Row { node, rect, clip: None, surface: Surface::Face });
    }

    /// In the middle of a line that starts at `y`.
    pub fn spark(&mut self, y: i32, line_h: i32, failed: bool, theme: &Theme) {
        self.part.sparks.push((sign_at(0, y, line_h, theme), failed));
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
    let w = px(WIDTH * theme.sizes.text.max(1.0)).min(screen.w - 12);
    let inner = w - PAD * 2;
    let mut rows = Rows::default();
    if !content.talk.is_empty() {
        // It gets the space that everything below it leaves.
        let mut below = Rows::default();
        rows_below(&mut below, &content, inner, theme, view);
        let most = (area.h - MARGIN - PAD * 2 - below.y - TALK_EDGE).min(area.h * MAX_TALK / 100);
        talk_rows(&mut rows, &content, most.max(0), inner, theme, view);
    } else if let Some(answer) = &content.answer {
        answer_rows(&mut rows, answer, inner, theme, view);
    }
    rows_below(&mut rows, &content, inner, theme, view);

    let h = (rows.y + PAD * 2).min(area.h - MARGIN);
    let ground = Rect::new(centered(screen.w, w), area.bottom() - MARGIN - h, w, h);
    place(rows, ground, screen, theme, view)
}

/// What the agent does now, its question, and the input.
fn rows_below(rows: &mut Rows, content: &BoxContent, inner: i32, theme: &Theme, view: &ViewState) {
    if let Some((stage, line)) = &content.work {
        work_row(rows, *stage, line, content.see_work, inner, theme);
    }
    if let Some(card) = &content.card {
        card_rows(rows, card, inner, theme);
    }
    if let Some((notice, button)) = &content.notice {
        notice_row(rows, notice, button.as_ref(), inner, theme);
        return;
    }
    if let Some((words, failed)) = &content.no_ideas {
        words_row(rows, words, *failed, inner, theme);
    }
    found_rows(rows, content, inner, theme);
    ask_rows(rows, content, inner, theme, view);
}

fn work_row(rows: &mut Rows, stage: Stage, line: &str, see_work: &str, inner: i32, theme: &Theme) {
    let is_paused = stage == Stage::Paused;
    let (id, label) = if is_paused { (RESUME, tr("Continue")) } else { (STOP, tr("Stop")) };
    let mut buttons = vec![UiNode::button(id, label, ButtonKind::Plain)];
    if !is_paused {
        buttons.push(UiNode::button(WORK_STEPS, see_work, ButtonKind::Plain));
    }
    let sizes = buttons.iter().map(|button| natural_size(button, inner, theme));
    let sizes: Vec<Size> = sizes.collect();
    let h = sizes[0].h;
    let buttons_w: i32 = sizes.iter().map(|size| size.w).sum();
    let line_h = line_height(theme, TextStyle::Normal);
    let text_w = inner - indent(theme) - buttons_w - GAP;
    let line = shorten(line, theme.body, text_w as f32);
    rows.part.work = Some((sign_at(0, rows.y, h, theme), stage));
    let text = Rect::new(indent(theme), rows.y + centered(h, line_h), text_w, line_h);
    rows.put(UiNode::text(line, TextStyle::Normal), text);
    let mut right = inner;
    for (button, size) in buttons.into_iter().zip(sizes) {
        right -= size.w;
        rows.put(button, Rect::new(right, rows.y, size.w, h));
    }
    rows.y += h + GAP;
}

fn notice_row(rows: &mut Rows, notice: &str, button: Option<&UiNode>, inner: i32, theme: &Theme) {
    let button_w = button.map_or(0, |button| natural_size(button, inner, theme).w);
    let (h, line_h) = (px(theme.control_h), line_height(theme, TextStyle::Normal));
    let text_w = inner - indent(theme) - button_w - GAP;
    rows.spark(rows.y, h, false, theme);
    let text = Rect::new(indent(theme), rows.y + centered(h, line_h), text_w, line_h);
    rows.put(UiNode::text(notice, TextStyle::Normal), text);
    let place = Rect::new(inner - button_w, rows.y, button_w, h);
    button.into_iter().for_each(|button| rows.put(button.clone(), place));
    rows.y += h;
}

/// What there is to say in the place of ideas.
fn words_row(rows: &mut Rows, words: &str, failed: bool, inner: i32, theme: &Theme) {
    let line_h = line_height(theme, TextStyle::Normal);
    let text_w = inner - indent(theme);
    let lines = text_lines(theme, words, TextStyle::Normal, text_w).len() as i32;
    rows.spark(rows.y, line_h, failed, theme);
    let text = Rect::new(indent(theme), rows.y, text_w, line_h * lines);
    rows.put(UiNode::text(words, TextStyle::Normal), text);
    rows.y += line_h * lines + 12;
    rows.part.line = Some(line_from_edge_to_edge(rows.y, inner, theme));
    rows.y += 12;
}

/// The results of the search, best first, and the row that asks the agent. They reach a little
/// further than the input, so that their pictures are above its text.
fn found_rows(rows: &mut Rows, content: &BoxContent, inner: i32, theme: &Theme) {
    if content.rows.is_empty() {
        return;
    }
    let row_h = px(theme.menu_row_h()).clamp(24, px(theme.tall(34.0)));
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

pub(super) fn line_from_edge_to_edge(y: i32, inner: i32, theme: &Theme) -> Rect {
    let edge = px(theme.agent_box.border.0.max(1.0));
    Rect::new(edge - PAD, y, inner + (PAD - edge) * 2, 1)
}

/// What the request is about, and the input.
fn ask_rows(rows: &mut Rows, content: &BoxContent, inner: i32, theme: &Theme, view: &ViewState) {
    if let Some(note) = &content.note {
        let lines = text_lines(theme, note, TextStyle::Dim, inner).len() as i32;
        let h = lines * line_height(theme, TextStyle::Dim);
        rows.put(UiNode::text(note, TextStyle::Dim), Rect::new(0, rows.y, inner, h));
        rows.y += h + GAP;
    }
    if !content.chips.is_empty() {
        chips(rows, content, inner, theme, view);
    }

    let (key_w, key_h) = (px(theme.key_w(tr("key|Enter"))), px(theme.key_h()));
    let word_w = match content.enter {
        "" => 0,
        word => text_width(theme.small, word) + 6,
    };
    let text_w = inner - key_w - GAP - word_w;
    let look = Lettering::in_box(theme, TextStyle::Normal);
    let lines =
        text_lines(theme, &view.agent_box.draft, TextStyle::Normal, look.text_width(text_w));
    let lines = lines.len().clamp(1, MAX_INPUT_LINES);
    let least = px(theme.control_h.max(theme.tall(32.0))) + 4;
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
        select_all: false,
        keys: false,
        own: false,
    };
    rows.put(input, Rect::new(0, rows.y, text_w, h));
    rows.y += h;
}

fn chips(rows: &mut Rows, content: &BoxContent, inner: i32, theme: &Theme, view: &ViewState) {
    let chips = &content.chips;
    let (chip_h, tool_w) = (chip_height(theme), tool_side(theme));
    let icon_w = px(theme.small_icon());
    let mut x = 0;
    let mode_w = content.mode.as_ref().map_or(0, |mode| px(theme.mode_w(label_of(mode))) + 6);
    let room = inner - tool_w * 3 - 14 - mode_w;
    let most = room / chips.len().max(1) as i32 - 6;
    for chip in chips {
        let UiNode::Button { label, icon, kind, .. } = chip else { continue };
        let ends = match (icon, kind) {
            (_, ButtonKind::Plain) => 20,
            (Some(_), _) => icon_w + 40,
            (None, _) => 38,
        };
        let chip_w = (text_width(theme.small, label) + ends).min(most);
        rows.put(chip.clone(), Rect::new(x, rows.y, chip_w, chip_h));
        x += chip_w + 6;
    }
    if content.note.is_some() {
        rows.y += chip_h + GAP;
        return;
    }
    let tool = |id: &str, icon, tip, active| UiNode::Button {
        id: id.into(),
        label: String::new(),
        kind: ButtonKind::Normal,
        disabled: false,
        icon: Some(icon),
        tip: String::from(tip),
        active,
        tone: Tone::Neutral,
    };
    let is_pointing = view.agent_box.is_pointing;
    let point = tool(POINT, IconName::Target, tr("Point at something in a window"), is_pointing);
    let has_ideas = view.agent_box.ideas.is_some();
    let suggest = tool(IDEAS, IconName::Agent, tr("Suggest what to do next"), has_ideas);
    let mut right = inner - tool_w;
    if content.can_grow {
        let is_grown = view.agent_box.is_grown;
        let tip = if is_grown { tr("Hide the conversation") } else { tr("Show the conversation") };
        let grow = UiNode::icon_button(GROW, IconName::Up, tip, true);
        rows.put(grow, Rect::new(right, rows.y, tool_w, chip_h));
        right -= tool_w + 4;
    }
    rows.put(point, Rect::new(right, rows.y, tool_w, chip_h));
    right -= tool_w + 4;
    rows.put(suggest, Rect::new(right, rows.y, tool_w, chip_h));
    if let Some(mode) = &content.mode {
        rows.put(mode.clone(), Rect::new(right - mode_w, rows.y, mode_w - 6, chip_h));
    }
    rows.y += chip_h + GAP;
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
    part.work = part.work.map(|(sign, stage)| (moved(sign), stage));
    part.talk.clip = moved(part.talk.clip);
    part.talk.bubbles.iter_mut().for_each(|bubble| *bubble = moved(*bubble));
    part.talk.signs.iter_mut().for_each(|(sign, _)| *sign = moved(*sign));
    part.card = part.card.map(|(ground, sign, icon)| (moved(ground), moved(sign), icon));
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
    for Row { node, rect, clip, surface } in rows.widgets {
        let (rect, clip) = (moved(rect), clip.map_or(screen, moved).intersect(screen));
        if let UiNode::Input { id, value, rows, .. } = &node
            && id == BOX_INPUT
        {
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
        let inside = Inside { window: DESKTOP, clip, surface };
        placed.extend(super::place_own(&node, rect, inside, theme, view));
    }
    placed
}
