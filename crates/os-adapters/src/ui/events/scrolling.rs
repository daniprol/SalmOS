//! The wheel, scroll bars, and scrolling to what the keyboard is on.

use os_core::{Message, UiNode};

use super::mouse::Grab;
use super::terminal::part_of;
use super::{Controller, Key, Scene, find};
use crate::ui::hit::{BarPart, scroll_at};
use crate::ui::layout::{Parts, Placed, ScrollArea};
use crate::ui::view_state::{SCROLL_END, ViewState, WINDOW_BODY, WidgetKey};

/// How far one press of an arrow goes.
const STEP: i32 = 22;

impl Controller {
    /// The layout scrolls an input so that its caret shows. This makes that the starting point
    /// for whatever happens next. A `Scroll` or a terminal that shows everything starts again, so
    /// that a log follows its end after it was cleared.
    pub(super) fn remember_scroll(&mut self, scene: Scene) {
        let shows_all = |placed: &&Placed| match &placed.parts {
            Parts::Scroll(area) => area.max == 0,
            Parts::Terminal(part) => part.scroll.is_none(),
            Parts::ChatLog(part) => part.scroll.is_none(),
            _ => false,
        };
        for placed in scene.layout.all().filter(shows_all) {
            self.view.scroll.remove(&find::placed_key(placed));
        }
        let Some(focus) = &self.view.focus else { return };
        // A terminal follows its end until somebody scrolls, and so do steps.
        let is_steps =
            matches!(find::node(scene.desktop, focus), Some(UiNode::Steps { follow: true, .. }));
        if is_steps || part_of(scene, focus).is_some() {
            return;
        }
        let area = area_of(scene, focus);
        if let Some(area) = area.filter(|area| area.max > 0) {
            self.view.scroll.insert(focus.clone(), area.offset);
        }
    }

    pub(super) fn wheel(&mut self, dy: i32, scene: Scene) -> Option<Message> {
        if self.view.has_popup() {
            return None;
        }
        if let Some(message) = self.wheel_on_picture(dy, scene) {
            return Some(message);
        }
        if let Some((key, area)) = scroll_at(scene.layout, self.mouse.0, self.mouse.1) {
            self.scroll_to(key, area.offset + dy, scene);
        }
        None
    }

    /// Scrolls as far as there is something to see. A `Scroll` or a terminal at its end stays there when its
    /// content grows.
    pub(super) fn scroll_to(&mut self, key: WidgetKey, offset: i32, scene: Scene) {
        let Some(placed) = find::placed(scene.layout, &key) else { return };
        let Some(area) = placed.scroll_area() else { return };
        if self.view.focus.as_ref() == Some(&key) {
            self.view.caret.scrolled_away = true;
        }
        if let Parts::Feed(part) = &placed.parts {
            self.view.feeds.insert(key, part.place_at(offset));
            return;
        }
        if let Parts::Document(part) = &placed.parts {
            let view = self.view.documents.entry(key).or_default();
            (view.place, view.shows_caret) = (part.place_at(offset), false);
            return;
        }
        let can_follow = follows_end(placed) || is_talk(placed, &self.view);
        let follows = can_follow && offset >= area.max;
        let offset = if follows { SCROLL_END } else { offset.clamp(0, area.max) };
        self.view.scroll.insert(key, offset);
    }

    pub(super) fn press_scroll_bar(&mut self, key: WidgetKey, part: BarPart, scene: Scene) {
        let Some(area) = area_of(scene, &key) else { return };
        let page = (area.view.h - STEP).max(STEP);
        let step = match part {
            BarPart::ArrowUp => -STEP,
            BarPart::ArrowDown => STEP,
            BarPart::AboveThumb => -page,
            BarPart::BelowThumb => page,
            BarPart::Thumb => {
                self.hold(Grab::Thumb { key, offset: self.mouse.1 - area.thumb.y });
                return;
            }
        };
        self.scroll_to(key, area.offset + step, scene);
    }

    /// Scrolls the innermost part around a widget so that the widget shows.
    pub(super) fn scroll_into_view(&mut self, key: &WidgetKey, scene: Scene) {
        let Some(widget) = find::placed(scene.layout, key) else { return };
        let around = |placed: &&Placed| {
            let is_around = match (&*placed.node, &placed.parts) {
                (_, Parts::Window(_)) => true,
                (node @ UiNode::Scroll { .. }, _) => node.find(&key.widget).is_some(),
                _ => false,
            };
            is_around && placed.window == key.window && placed.scroll_area().is_some()
        };
        let Some(outer) = scene.layout.all().filter(around).last() else { return };
        let Some(area) = outer.scroll_area() else { return };
        let above = widget.clip.y - widget.rect.y;
        let below = widget.rect.bottom() - widget.clip.bottom();
        let by = if above > 0 { -above } else { below.max(0) };
        if by != 0 {
            let scroll_key = match outer.parts {
                Parts::Window(_) => WidgetKey::new(outer.window, WINDOW_BODY),
                _ => find::placed_key(outer),
            };
            self.scroll_to(scroll_key, area.offset + by, scene);
        }
    }

    /// Without a list or a text in the way, these keys scroll the front window.
    pub(super) fn scroll_window(&mut self, key: Key, scene: Scene) {
        let Some(front) = &scene.desktop.focused else { return };
        let body = WidgetKey::new(front, WINDOW_BODY);
        let Some(area) = area_of(scene, &body) else { return };
        let offset = match key {
            Key::Up => area.offset - STEP,
            Key::Down => area.offset + STEP,
            Key::PageUp => area.offset - area.view.h,
            Key::PageDown => area.offset + area.view.h,
            Key::Home => 0,
            Key::End => area.max,
            _ => return,
        };
        self.scroll_to(body, offset, scene);
    }
}

/// Whether it stays at its end when its content grows.
fn follows_end(placed: &Placed) -> bool {
    matches!(placed.parts, Parts::Scroll(_) | Parts::Terminal(_) | Parts::ChatLog(_))
        || matches!(*placed.node, UiNode::Steps { follow: true, .. })
}

fn is_talk(placed: &Placed, view: &ViewState) -> bool {
    matches!(placed.parts, Parts::AgentBox(_)) && view.agent_box.is_grown
}

pub(super) fn area_of<'s>(scene: Scene<'s>, key: &WidgetKey) -> Option<&'s ScrollArea> {
    find::placed(scene.layout, key)?.scroll_area()
}
