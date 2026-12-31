//! Clicks and drags: on widgets, menus, windows and text.

use os_core::{Block, Message, Spot, UiNode};
use serde_json::json;

use super::scrolling::area_of;
use super::windows::drag_window;
use super::{Controller, Mods, Scene, find, os_message};
use crate::ui::hit::{Hit, hit, hover, quiet_at};
use crate::ui::layout::{DISMISS, Parts};
use crate::ui::rect::Rect;
use crate::ui::view_state::{DESKTOP, WidgetKey};

const DOUBLE_CLICK_MS: u64 = 400;
/// The mouse has to move this far before a click becomes a drag.
const DRAG_START: i32 = 3;

/// The mouse button is down.
pub struct Press {
    at: (i32, i32),
    /// The mouse moved far enough to be dragging something.
    pub(super) moved: bool,
    pub grab: Grab,
}

/// What the mouse button is holding.
#[derive(Debug, Clone, PartialEq)]
pub enum Grab {
    /// A button, checkbox or icon, which does something when it is let go.
    Widget(WidgetKey),
    TitleButton(Hit),
    /// One of the answers to the question.
    Answer(&'static str),
    /// The title bar or, for `resize`, the corner. `from` is where the window was.
    Window {
        id: String,
        from: Rect,
        resize: bool,
    },
    /// The mouse is `offset` pixels below the top of the thumb.
    Thumb {
        key: WidgetKey,
        offset: i32,
    },
    Slider(WidgetKey),
    /// The line between two sides. The left one is `offset` pixels narrower than the mouse is far from the left.
    Line {
        key: WidgetKey,
        offset: i32,
    },
    /// The cross of a tab.
    Cross {
        key: WidgetKey,
        index: usize,
    },
    Chart {
        key: WidgetKey,
        index: usize,
        series: usize,
    },
    /// Selecting text in the focused input or terminal.
    Text(WidgetKey),
    /// Selecting what was said in a conversation.
    ChatLog(WidgetKey),
    /// Selecting in a document.
    Document(WidgetKey),
    /// The right edge of a column, which is `offset` pixels wider than the mouse is far from the left.
    ColumnEdge {
        key: WidgetKey,
        column: usize,
        offset: i32,
    },
    /// The corner of the cells `from`, which goes on with them in others.
    Handle {
        key: WidgetKey,
        from: Block,
    },
    /// The picture of a web page.
    Picture(WidgetKey),
    Menu {
        just_opened: bool,
    },
    /// A row that can be dragged. When it `collapses`, a click without a drag selects only this row.
    Row {
        key: WidgetKey,
        index: usize,
        collapses: bool,
    },
    /// An icon on the desktop. One in the dock is a `Widget`, because a click opens it.
    Icon(WidgetKey),
}

pub struct Click {
    target: Option<Hit>,
    at: (i32, i32),
    at_ms: u64,
}

impl Click {
    pub(super) fn is_at(&self, x: i32, y: i32) -> bool {
        (x - self.at.0).abs().max((y - self.at.1).abs()) < DRAG_START
    }
}

impl Controller {
    pub(super) fn mouse_down(&mut self, x: i32, y: i32, mods: Mods, scene: Scene) -> Vec<Message> {
        self.mouse = (x, y);
        self.press = None;
        let hit = hit(scene.layout, x, y);
        let is_double = self.is_double_click(&hit, scene.now_ms);
        if self.question.is_some() {
            match hit {
                Some(Hit::Answer(answer)) if self.can_answer(scene) => {
                    self.hold(Grab::Answer(answer))
                }
                Some(Hit::ScrollBar { key, part }) => self.press_scroll_bar(key, part, scene),
                _ => {}
            }
            return Vec::new();
        }
        self.view.recording = None;
        if self.view.switcher.is_some() {
            return self.press_in_switcher(&hit);
        }
        if std::mem::take(&mut self.view.shows_shortcuts) {
            return Vec::new();
        }
        let is_in_box = scene.layout.agent_box.first().is_some_and(|it| it.rect.contains(x, y));
        if !is_in_box && (mods.alt || self.view.agent_box.is_pointing) {
            return self.point_at_widget(&hit, scene);
        }
        let mut messages = Vec::new();
        if self.view.has_popup() {
            if scene.layout.popup.as_ref().is_some_and(|popup| popup.rect.contains(x, y)) {
                self.hold(Grab::Menu { just_opened: false });
                return Vec::new();
            }
            let open = self.view.open.clone();
            messages.extend(self.finish_typed_day(scene));
            if open.is_some_and(|open| hit == Some(Hit::Opener(open))) {
                return messages;
            }
        }
        let is_ask = matches!(&hit, Some(Hit::Button(key)) if key.window == DESKTOP);
        if self.view.agent_box.open && !is_in_box && !is_ask {
            self.click_beside_box(scene.desktop);
        }
        let Some(hit) = hit else {
            self.view.focus = None;
            return messages;
        };
        messages.extend(bring_to_front(&hit, scene));
        if let Hit::FeedRow { key, index, spot } = hit {
            messages.extend(self.press_on_feed(key, (index, spot), is_double, mods, scene));
            return messages;
        }
        if let Hit::Button(button) = &hit {
            messages.extend(self.hand_in_secret(button, scene));
        }
        messages.extend(self.press_on(hit, is_double, mods, scene));
        messages
    }

    pub(super) fn mouse_move(&mut self, x: i32, y: i32, scene: Scene) -> Vec<Message> {
        self.mouse = (x, y);
        let Some(press) = &mut self.press else {
            self.hover(scene);
            if self.view.agent_box.is_pointing {
                self.point_with_mouse(scene);
            }
            return Vec::new();
        };
        let distance = (x - press.at.0).abs().max((y - press.at.1).abs());
        press.moved |= distance >= DRAG_START;
        // Copies, because following the mouse changes the controller.
        let (grab, at, moved) = (press.grab.clone(), press.at, press.moved);
        match grab {
            Grab::Menu { .. } => self.hover(scene),
            Grab::Row { key, index, .. } if moved => self.carry_rows(&key, index, scene),
            Grab::Icon(key) if moved => self.carry_icon(&key, at, scene),
            Grab::Widget(key) if moved && is_in_dock(&key, scene) => {
                self.view.pressed = None;
                self.carry_icon(&key, at, scene);
            }
            Grab::Widget(key) if moved && self.leaves_task(&key, scene) => {
                self.view.pressed = None;
                self.carry_rows(&key, 0, scene);
            }
            Grab::Widget(key) => {
                // Back on the task it is a click again.
                (self.view.carried, self.view.held) = (None, None);
                let hit = hit(scene.layout, x, y);
                let is_over = hit.as_ref().and_then(find::key_of) == Some(&key);
                self.view.pressed = is_over.then_some(key);
            }
            Grab::Window { id, from, resize } if moved => {
                let moved = drag_window(from, (x - at.0, y - at.1), resize, scene);
                self.dropped = None;
                self.view.dragging = Some((id, moved));
            }
            Grab::Thumb { key, offset } => {
                if let Some(area) = area_of(scene, &key) {
                    self.scroll_to(key, area.offset_for_thumb(y - offset), scene);
                }
            }
            Grab::Slider(key) => self.slide_to_mouse(&key, scene),
            Grab::Line { key, offset } if moved => self.drag_line(&key, offset, scene),
            Grab::Picture(key) if moved => {
                return self.drag_on_picture(&key, scene).into_iter().collect();
            }
            Grab::Document(key) if moved => self.drag_in_document(&key, (x, y), scene),
            Grab::ColumnEdge { key, column, offset } if moved => {
                self.drag_edge(&key, column, x + offset);
            }
            Grab::Handle { key, from } if moved => self.drag_handle(&key, from, scene),
            Grab::ChatLog(key) if moved => {
                let part = super::chat_log::part_of(scene, &key);
                if let (Some(part), Some(selected)) = (part, &mut self.view.selected) {
                    selected.to = part.position_at(x, y);
                }
            }
            Grab::Text(key) if moved => self.drag_in_text(&key, x, y, scene),
            _ => {}
        }
        Vec::new()
    }

    /// Whether the mouse drags a task away. As long as it is on it, letting go is a click.
    fn leaves_task(&self, key: &WidgetKey, scene: Scene) -> bool {
        let is_task = matches!(
            find::node(scene.desktop, key),
            Some(UiNode::Checkbox { done_style: true, .. })
        );
        let (x, y) = self.mouse;
        is_task && find::placed(scene.layout, key).is_some_and(|it| !it.rect.contains(x, y))
    }

    /// Selects up to the mouse in an input or a terminal.
    fn drag_in_text(&mut self, key: &WidgetKey, x: i32, y: i32, scene: Scene) {
        let placed = find::placed(scene.layout, key);
        match placed.map(|placed| &placed.parts) {
            Some(Parts::TextArea(area)) => {
                self.view.caret.position = area.position_at(x, y);
                self.view.caret.scrolled_away = false;
            }
            Some(Parts::Terminal(part)) => self.select_up_to(part, part.position_at(x, y)),
            _ => {}
        }
    }

    pub(super) fn hold(&mut self, grab: Grab) {
        self.press = Some(Press { at: self.mouse, moved: false, grab });
    }

    /// The second click in the same place within a moment. A third one is a first one again.
    fn is_double_click(&mut self, hit: &Option<Hit>, now_ms: u64) -> bool {
        let target = match hit {
            Some(Hit::Input { key, .. }) => Some(Hit::Input { key: key.clone(), position: 0 }),
            Some(Hit::Terminal { key, .. }) => Some(Hit::Terminal { key: key.clone(), at: 0 }),
            Some(Hit::ChatLog { key, .. }) => Some(Hit::ChatLog { key: key.clone(), at: 0 }),
            Some(Hit::Document { key, side, .. }) => {
                let (key, side) = (key.clone(), *side);
                Some(Hit::Document { key, at: Spot::default(), side })
            }
            Some(Hit::Chart { .. }) => None,
            Some(Hit::Picture { key, .. }) => Some(Hit::Picture { key: key.clone(), at: (0, 0) }),
            other => other.clone(),
        };
        let at = self.mouse;
        let is_double = self.last_click.take().is_some_and(|last| {
            let distance = (at.0 - last.at.0).abs().max((at.1 - last.at.1).abs());
            last.target == target
                && distance <= DRAG_START
                && now_ms.saturating_sub(last.at_ms) <= DOUBLE_CLICK_MS
        });
        if !is_double {
            self.last_click = Some(Click { target, at, at_ms: now_ms });
        }
        is_double
    }

    /// Chooses the widget that the next request is about, and opens the box to write it. A click
    /// beside all widgets chooses nothing.
    fn point_at_widget(&mut self, hit: &Option<Hit>, scene: Scene) -> Vec<Message> {
        self.point_with_mouse(scene);
        if self.view.pointed.is_some() || self.view.agent_box.open {
            self.ask_about(self.view.pointed.clone(), scene);
        }
        self.view.agent_box.is_pointing = false;
        hit.as_ref().map(|hit| bring_to_front(hit, scene)).unwrap_or_default()
    }

    fn hover(&mut self, scene: Scene) {
        let hit = hit(scene.layout, self.mouse.0, self.mouse.1);
        if let (Some(Hit::Tile(index)), Some(switcher)) = (&hit, &mut self.view.switcher) {
            switcher.chosen = *index;
        }
        hover(&mut self.view, scene.layout, hit.as_ref());
        self.view.near = quiet_at(scene.layout, self.mouse.0, self.mouse.1);
        if let (Some(menu), Some(popup)) = (&mut self.view.context, &scene.layout.popup) {
            if let Some(Hit::PopupItem { index, .. }) = hit {
                menu.picked = popup.items.get(index).map(|item| item.does.clone());
            }
            return;
        }
        let Some(open) = &self.view.open else { return };
        match hit {
            Some(Hit::PopupItem { index, .. }) => self.view.popup_item = Some(index),
            // Sliding along the menu bar opens one menu after the other.
            Some(Hit::Opener(key)) if key.window == open.window && key != *open => {
                let is_menu =
                    |key| matches!(find::node(scene.desktop, key), Some(UiNode::Menu { .. }));
                if is_menu(open) && is_menu(&key) {
                    self.close_popup();
                    self.view.open = Some(key);
                }
            }
            _ => {}
        }
    }
}

/// Icons in the dock open with one click, like the buttons of a taskbar.
pub(super) fn is_in_dock(key: &WidgetKey, scene: Scene) -> bool {
    scene.layout.dock.iter().any(|item| item.id() == Some(&key.widget))
}

/// Clicking on a window behind others brings it to the front. The click itself still counts.
pub(super) fn bring_to_front(hit: &Hit, scene: Scene) -> Vec<Message> {
    if matches!(hit, Hit::Button(key) if key.widget == DISMISS) {
        return Vec::new();
    }
    let window = find::window_of(hit).filter(|id| scene.desktop.focused.as_deref() != Some(id));
    window.map(|id| os_message(id, "os.focus", json!({}))).into_iter().collect()
}
