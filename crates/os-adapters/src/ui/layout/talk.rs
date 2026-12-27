//! What the agent box shows above its input: the last answer, or the whole conversation.

use os_core::{IconName, TextStyle, UiNode, tr};
use os_look::Theme;
use os_look::text::shorten;
use os_look::widgets::Stage;

use super::Surface;
use super::agent_box::{
    GAP, Row, Rows, TalkPart, indent, line_from_edge_to_edge, sign_at, tool_side,
};
use super::scroll::ScrollArea;
use super::size::{line_height, natural_size, text_lines};
use crate::ui::agent_box::{ANSWER, Answer, BoxContent, CLOSE_ANSWER};
use crate::ui::font::text_width;
use crate::ui::rect::{Rect, centered, px};
use crate::ui::talk::Said;
use crate::ui::view_state::{DESKTOP, SCROLL_END, ViewState, WidgetKey};

const MAX_ANSWER_LINES: i32 = 8;
/// Around the words in a bubble.
const BUBBLE_X: i32 = 12;
const BUBBLE_Y: i32 = 6;
/// Between two people who speak, and between two things that the agent did.
const TURN_GAP: i32 = 12;
const STEP_GAP: i32 = 2;

pub(super) fn answer_rows(
    rows: &mut Rows,
    answer: &Answer,
    inner: i32,
    theme: &Theme,
    view: &ViewState,
) {
    let line_h = line_height(theme, TextStyle::Normal);
    let (indent, tool_w) = (indent(theme), tool_side(theme));
    let text_w = inner - indent - tool_w - 12;
    let node = UiNode::text(answer.text.clone(), TextStyle::Normal);
    let lines = text_lines(theme, &answer.text, TextStyle::Normal, text_w).len();
    let content_h = lines as i32 * line_h;
    let shown_h = content_h.min(MAX_ANSWER_LINES * line_h);
    let mut top = 0;
    if let Some(about) = &answer.about {
        let about = shorten(about, theme.body, text_w as f32);
        top = line_height(theme, TextStyle::Dim) + 2;
        rows.put(UiNode::text(about, TextStyle::Dim), Rect::new(indent, 0, text_w, top));
    }
    let shown = Rect::new(indent, top, text_w + 6, shown_h);
    let mut offset = 0;
    if content_h > shown_h {
        let bar_w = px(theme.scroll_w);
        let bar = Rect::new(inner - bar_w, tool_w + 2, bar_w, top + shown_h - tool_w - 2);
        let wanted = view.scroll_offset(DESKTOP, ANSWER);
        let scroll = ScrollArea::new(shown, bar, content_h, shown_h, wanted, theme);
        offset = scroll.offset;
        rows.part.scroll = Some(scroll);
    }
    rows.spark(0, line_h, answer.failed, theme);
    let rect = Rect::new(indent, top - offset, text_w, content_h);
    rows.widgets.push(Row { node, rect, clip: Some(shown), surface: Surface::Face });
    if !answer.is_growing {
        let close =
            UiNode::icon_button(CLOSE_ANSWER, IconName::Close, tr("Close the answer"), true);
        let close_y = centered(line_h, tool_w);
        rows.put(close, Rect::new(inner - tool_w + 4, close_y, tool_w, tool_w));
    }

    rows.y = top + shown_h + GAP;
    buttons(rows, &answer.buttons(lines), indent, inner, theme);
}

/// The conversation, with the newest words at the bottom. It takes `most` pixels, and the rest
/// scrolls.
pub(super) fn talk_rows(
    rows: &mut Rows,
    content: &BoxContent,
    most: i32,
    inner: i32,
    theme: &Theme,
    view: &ViewState,
) {
    let bar_w = px(theme.scroll_w);
    let mut talk = Talk::new(&content.talk, inner, theme);
    if talk.y > most {
        talk = Talk::new(&content.talk, inner - bar_w - 6, theme);
    }
    let shown_h = talk.y.min(most);
    let clip = Rect::new(0, 0, inner, shown_h);
    let key = WidgetKey::new(DESKTOP, ANSWER);
    let wanted = view.scroll.get(&key).copied().unwrap_or(SCROLL_END);
    let bar = Rect::new(inner - bar_w + 6, 0, bar_w, shown_h);
    let scroll = ScrollArea::new(clip, bar, talk.y, shown_h, wanted, theme);
    let moved = |rect: Rect| Rect { y: rect.y - scroll.offset, ..rect };
    rows.part.talk = TalkPart {
        clip,
        bubbles: talk.part.bubbles.into_iter().map(moved).collect(),
        signs: talk.part.signs.into_iter().map(|(rect, stage)| (moved(rect), stage)).collect(),
    };
    let texts = talk.texts.into_iter();
    rows.widgets.extend(texts.map(|(node, rect, surface)| Row {
        node,
        rect: moved(rect),
        clip: Some(clip),
        surface,
    }));
    if scroll.max > 0 {
        rows.part.scroll = Some(scroll);
    }

    rows.y = shown_h + GAP;
    let last = content.answer.as_ref().filter(|_| content.work.is_none());
    let what_to_do = last.map_or(Vec::new(), |answer| {
        answer.buttons(text_lines(theme, &answer.text, TextStyle::Normal, inner).len())
    });
    buttons(rows, &what_to_do, 0, inner, theme);
}

/// What can be done with an answer, and the line below it.
fn buttons(rows: &mut Rows, buttons: &[UiNode], left: i32, inner: i32, theme: &Theme) {
    let mut x = left;
    let h = px(theme.control_h.min(theme.tall(28.0)));
    for button in buttons {
        let button_w = natural_size(button, inner, theme).w;
        if x > left && x + button_w > inner {
            (x, rows.y) = (left, rows.y + h + GAP);
        }
        rows.put(button.clone(), Rect::new(x, rows.y, button_w, h));
        x += button_w + GAP;
    }
    rows.y += if buttons.is_empty() { 4 } else { h + 12 };
    rows.part.line = Some(line_from_edge_to_edge(rows.y, inner, theme));
    rows.y += 12;
}

/// Puts one after the other what was said. The places count from the top of the conversation.
struct Talk<'t> {
    theme: &'t Theme,
    w: i32,
    y: i32,
    part: TalkPart,
    texts: Vec<(UiNode, Rect, Surface)>,
}

impl<'t> Talk<'t> {
    fn new(said: &[Said], w: i32, theme: &'t Theme) -> Self {
        let mut talk = Talk { theme, w, y: 0, part: TalkPart::default(), texts: Vec::new() };
        let mut after_step = None;
        for said in said {
            let is_step = matches!(said, Said::Did(_));
            talk.y += match after_step {
                None => 0,
                Some(true) if is_step => STEP_GAP,
                Some(_) => TURN_GAP,
            };
            talk.put(said);
            after_step = Some(is_step);
        }
        talk
    }

    fn put(&mut self, said: &Said) {
        let line_h = line_height(self.theme, TextStyle::Normal);
        match said {
            Said::ByPerson(words) => self.bubble(words, line_h),
            Said::Did(step) => {
                self.part.signs.push((self.sign(line_h), Stage::Done));
                let w = self.w - indent(self.theme);
                let step = shorten(step, self.theme.body, w as f32).into_owned();
                let text = UiNode::text(step, TextStyle::Dim);
                self.texts.push((
                    text,
                    Rect::new(indent(self.theme), self.y, w, line_h),
                    Surface::Face,
                ));
                self.y += line_h;
            }
            Said::ByAgent(words) => self.words(words, 0, line_h),
            Said::Problem(problem) => {
                self.part.signs.push((self.sign(line_h), Stage::Failed));
                self.words(problem, indent(self.theme), line_h);
            }
        }
    }

    fn sign(&self, line_h: i32) -> Rect {
        sign_at(0, self.y, line_h, self.theme)
    }

    fn words(&mut self, words: &str, x: i32, line_h: i32) {
        let w = self.w - x;
        let lines = text_lines(self.theme, words, TextStyle::Normal, w).len() as i32;
        let rect = Rect::new(x, self.y, w, lines * line_h);
        self.texts.push((UiNode::text(words, TextStyle::Normal), rect, Surface::Face));
        self.y += rect.h;
    }

    /// At the right, as wide as its longest line.
    fn bubble(&mut self, words: &str, line_h: i32) {
        let most = self.w * 5 / 6 - BUBBLE_X * 2;
        let lines = text_lines(self.theme, words, TextStyle::Normal, most);
        let widest = lines.iter().map(|line| text_width(self.theme.body, &words[line.clone()]));
        let w = (widest.max().unwrap_or(0) + 1).min(most);
        let h = lines.len() as i32 * line_h;
        let bubble =
            Rect::new(self.w - w - BUBBLE_X * 2, self.y, w + BUBBLE_X * 2, h + BUBBLE_Y * 2);
        self.part.bubbles.push(bubble);
        let text = Rect::new(bubble.x + BUBBLE_X, bubble.y + BUBBLE_Y, w, h);
        self.texts.push((UiNode::text(words, TextStyle::Normal), text, Surface::Said));
        self.y += bubble.h;
    }
}
