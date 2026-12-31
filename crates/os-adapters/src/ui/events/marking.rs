//! The marks on what an agent did: a click on one says what there is to say, and a click on the star in the title goes
//! from one to the next. The click still does what it does without a mark.

use os_core::{AgentMark, Spot, UiNode};

use super::{Controller, Key, Scene};
use crate::ui::context_menu::{About, ContextMenu};
use crate::ui::hit::mark_at;
use crate::ui::layout::{CHANGED_MARK, Parts, Placed, placed_at};
use crate::ui::rect::Rect;
use crate::ui::view_state::{WINDOW_BODY, WidgetKey};

impl Controller {
    /// After a single click, which wasn't a drag.
    pub(super) fn open_card(&mut self, (x, y): (i32, i32), scene: Scene) {
        if self.view.has_popup() || self.question.is_some() || scene.layout.popup.is_some() {
            return;
        }
        if let Some(it) = mark_at(scene.layout, x, y).filter(|it| it.says_something()) {
            self.show_card(it.window, it.mark.id, (x, y));
        }
    }

    fn show_card(&mut self, window: &str, id: u64, at: (i32, i32)) {
        let about = About::Mark { window: window.into() };
        self.seen_mark = Some(id);
        let mark = Some(id);
        self.view.context = Some(ContextMenu { about, mark, at, picked: None, by_keys: false });
    }

    /// The card is in nobody's way: whoever types on has seen it. `true` when the key was for the card.
    pub(super) fn key_at_card(&mut self, key: Option<Key>) -> bool {
        let is_card = |menu: &mut ContextMenu| matches!(menu.about, About::Mark { .. });
        self.view.context.take_if(is_card).is_some() && key == Some(Key::Escape)
    }

    /// The next mark that the person should look at, or when there is none the next one of all.
    pub(super) fn go_to_next_mark(&mut self, window: &str, scene: Scene) {
        let Some(marks) = scene.desktop.marks.get(window) else { return };
        let has_doubts = marks.marks.iter().any(|mark| mark.doubt.is_some());
        let all: Vec<&AgentMark> =
            marks.marks.iter().filter(|mark| !has_doubts || mark.doubt.is_some()).collect();
        let seen = all.iter().position(|mark| Some(mark.id) == self.seen_mark);
        let next = seen.map_or(0, |seen| (seen + 1) % all.len());
        let Some(mark) = all.get(next) else { return };
        self.scroll_to_mark(window, mark, scene);
        let star = scene.layout.find(window, CHANGED_MARK);
        let at = star.map_or(self.mouse, |star| (star.rect.x, star.rect.bottom()));
        self.show_card(window, mark.id, at);
    }

    fn scroll_to_mark(&mut self, window: &str, mark: &AgentMark, scene: Scene) {
        let mut boxes = scene.layout.windows.iter().filter_map(|boxes| boxes.split_first());
        let Some((frame, content)) = boxes.find(|(frame, _)| frame.window == window) else {
            return;
        };
        let Some((placed, node)) = placed_at(frame, content, &mark.place.path) else { return };
        let Some(first) = placed.first() else { return };
        let row = mark.place.rows.map_or(0, |(row, _)| row);
        let key = WidgetKey::new(window, node.id().unwrap_or_default());
        match &first.parts {
            Parts::Rows(part) => {
                let row_h = part.rows.first().map_or(0, |(_, row)| row.h);
                let (top, view_h) = (row as i32 * row_h, part.view.h);
                let offset = part.scroll.as_ref().map_or(0, |area| area.offset);
                if top < offset || top + row_h > offset + view_h {
                    self.scroll_to(key, top - view_h / 3, scene);
                }
            }
            Parts::Document(_) => {
                let to = Spot { line: row, letter: mark.place.part.map_or(0, |(from, _)| from) };
                let view = self.view.documents.entry(key).or_default();
                (view.selection.from, view.selection.to) = (to, to);
                (view.shows_caret, view.is_jump) = (true, true);
            }
            _ => self.scroll_around(first, frame, content, scene),
        }
    }

    /// Scrolls what a widget without an id is in.
    fn scroll_around(&mut self, it: &Placed, frame: &Placed, content: &[Placed], scene: Scene) {
        let is_in = |rect: Rect| rect.x <= it.rect.x && rect.right() >= it.rect.right();
        let scrolls =
            content.iter().rev().filter(|placed| matches!(placed.parts, Parts::Scroll(_)));
        let around = scrolls.filter(|placed| is_in(placed.rect)).find(|placed| {
            let UiNode::Scroll { .. } = &*placed.node else { return false };
            holds(&placed.node, &it.node)
        });
        let (area, name) = match around {
            Some(placed) => (placed.scroll_area(), placed.id().unwrap_or_default()),
            None => (frame.scroll_area(), WINDOW_BODY),
        };
        let Some(area) = area else { return };
        if it.rect.y < area.view.y || it.rect.bottom() > area.view.bottom() {
            let offset = area.offset + it.rect.y - area.view.y - area.view.h / 3;
            self.scroll_to(WidgetKey::new(frame.window, name), offset, scene);
        }
    }
}

fn holds(node: &UiNode, inner: &UiNode) -> bool {
    std::ptr::eq(node, inner) || node.children().into_iter().any(|child| holds(child, inner))
}
