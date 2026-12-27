//! Clicks and drags: on widgets, menus, windows and text.

use os_core::{Block, Interaction, Message, Spot, UiNode};
use serde_json::json;

use super::scrolling::area_of;
use super::typing::caret_at_end;
use super::windows::drag_window;
use super::{Controller, Mods, Scene, find, message, os_message};
use crate::ui::hit::{DocumentSide, Hit, hit, hover, quiet_at};
use crate::ui::layout::Parts;
use crate::ui::rect::Rect;
use crate::ui::view_state::{BOX_INPUT, Caret, DESKTOP, WidgetKey};

const DOUBLE_CLICK_MS: u64 = 400;
/// The mouse has to move this far before a click becomes a drag.
const DRAG_START: i32 = 3;

/// The mouse button is down.
pub struct Press {
    at: (i32, i32),
    /// The mouse moved far enough to be dragging something.
    moved: bool,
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
        if self.view.has_popup() {
            if scene.layout.popup.as_ref().is_some_and(|popup| popup.rect.contains(x, y)) {
                self.hold(Grab::Menu { just_opened: false });
                return Vec::new();
            }
            let open = self.view.open.clone();
            self.close_popup();
            if open.is_some_and(|open| hit == Some(Hit::Opener(open))) {
                return Vec::new();
            }
        }
        let is_ask = matches!(&hit, Some(Hit::Button(key)) if key.window == DESKTOP);
        if self.view.agent_box.open && !is_in_box && !is_ask {
            self.click_beside_box(scene.desktop);
        }
        let Some(hit) = hit else {
            self.view.focus = None;
            return Vec::new();
        };
        let mut messages = bring_to_front(&hit, scene);
        if let Hit::FeedRow { key, index, spot } = hit {
            messages.extend(self.press_on_feed(key, (index, spot), is_double, mods, scene));
            return messages;
        }
        messages.extend(self.press_on(hit, is_double, mods, scene));
        messages
    }

    fn press_on(&mut self, hit: Hit, is_double: bool, mods: Mods, scene: Scene) -> Option<Message> {
        match hit {
            Hit::Icon(key) if key.window.is_empty() && !is_in_dock(&key, scene) => {
                self.view.focus = Some(key.clone());
                if is_double {
                    // From now on the keyboard is for what opens. Delete would remove the icon.
                    self.view.focus = None;
                    return Some(message(scene.desktop, &key, Interaction::Click));
                }
                self.hold(Grab::Icon(key));
            }
            Hit::Button(key) | Hit::Icon(key) | Hit::Checkbox { key, .. } => {
                // The box keeps the keyboard, and so does the window behind the taskbar.
                if key.window != DESKTOP && !key.window.is_empty() {
                    self.view.focus = Some(key.clone());
                }
                self.view.pressed = Some(key.clone());
                self.hold(Grab::Widget(key));
            }
            Hit::Opener(key) => {
                if matches!(find::node(scene.desktop, &key), Some(UiNode::Select { .. })) {
                    self.view.focus = Some(key.clone());
                }
                self.view.open = Some(key);
                self.hold(Grab::Menu { just_opened: true });
            }
            Hit::Item { key, index } => {
                self.view.focus = Some(key.clone());
                if let Some(messages) = self.press_on_row(&key, index, is_double, mods, scene) {
                    return messages.into_iter().next();
                }
                let node = find::node(scene.desktop, &key);
                let can_open = matches!(
                    node,
                    Some(UiNode::List { .. } | UiNode::Table { .. } | UiNode::Steps { .. })
                );
                // In a tree one click opens, and the second one of a fast pair must not close it again.
                let is_tree =
                    matches!(node, Some(UiNode::List { depths, .. }) if !depths.is_empty());
                let interaction = if is_double != is_tree && can_open {
                    Interaction::Open(index)
                } else {
                    Interaction::Pick(index)
                };
                return Some(message(scene.desktop, &key, interaction));
            }
            Hit::BesideRows(key) => {
                self.view.focus = Some(key.clone());
                if !mods.ctrl && !mods.shift {
                    return self.choose_rows(&key, None, Vec::new(), scene);
                }
            }
            // What a question is about can be read and scrolled.
            Hit::Input { key, .. } if key.window == DESKTOP && key.widget != BOX_INPUT => {}
            Hit::Input { key, position } => {
                self.press_in_text(key, position, is_double, mods, scene);
            }
            Hit::Terminal { key, at } => self.press_in_terminal(key, at, is_double, mods, scene),
            Hit::ChatLog { key, at } => self.press_in_chat_log(key, at, is_double, mods, scene),
            Hit::Document { key, side: DocumentSide::Edge(column), .. } if is_double => {
                return self.forget_width(&key, column, scene);
            }
            Hit::Document { key, at, side } => {
                self.press_in_document(key, (at, side), is_double, mods, scene);
            }
            Hit::Picture { key, at } => return Some(self.press_on_picture(key, at, is_double)),
            Hit::Slider(key) => {
                self.view.focus = Some(key.clone());
                self.slide_to_mouse(&key, scene);
                self.hold(Grab::Slider(key));
            }
            Hit::ScrollBar { key, part } => self.press_scroll_bar(key, part, scene),
            Hit::TitleButton { .. } => self.hold(Grab::TitleButton(hit)),
            Hit::TitleBar { window } if is_double => {
                return Some(os_message(&window, "os.zoom", json!({})));
            }
            Hit::TitleBar { window } => self.grab_window(window, false, scene),
            Hit::ResizeCorner { window } => self.grab_window(window, true, scene),
            Hit::Window { window } => {
                self.view.focus.take_if(|focus| focus.window != window);
            }
            Hit::PopupItem { .. } | Hit::Answer(_) | Hit::Tile(_) | Hit::Blocked => {}
            Hit::FeedRow { .. } => {}
        }
        None
    }

    pub(super) fn mouse_move(&mut self, x: i32, y: i32, scene: Scene) -> Vec<Message> {
        self.mouse = (x, y);
        let grabbed = self.press.as_mut().map(|press| {
            let distance = (x - press.at.0).abs().max((y - press.at.1).abs());
            press.moved |= distance >= DRAG_START;
            (press.grab.clone(), press.at, press.moved)
        });
        match grabbed {
            None if self.view.agent_box.is_pointing => {
                self.hover(scene);
                self.point_with_mouse(scene);
            }
            None | Some((Grab::Menu { .. }, ..)) => self.hover(scene),
            Some((Grab::Row { key, index, .. }, _, true)) => self.carry_rows(&key, index, scene),
            Some((Grab::Icon(key), at, true)) => self.carry_icon(&key, at, scene),
            Some((Grab::Widget(key), at, true)) if is_in_dock(&key, scene) => {
                self.view.pressed = None;
                self.carry_icon(&key, at, scene);
            }
            Some((Grab::Widget(key), ..)) => {
                let hit = hit(scene.layout, x, y);
                let is_over = hit.as_ref().and_then(find::key_of) == Some(&key);
                self.view.pressed = is_over.then_some(key);
            }
            Some((Grab::Window { id, from, resize }, at, true)) => {
                let moved = drag_window(from, (x - at.0, y - at.1), resize, scene);
                self.dropped = None;
                self.view.dragging = Some((id, moved));
            }
            Some((Grab::Thumb { key, offset }, ..)) => {
                if let Some(area) = area_of(scene, &key) {
                    self.scroll_to(key, area.offset_for_thumb(y - offset), scene);
                }
            }
            Some((Grab::Slider(key), ..)) => self.slide_to_mouse(&key, scene),
            Some((Grab::Picture(key), _, true)) => {
                return self.drag_on_picture(&key, scene).into_iter().collect();
            }
            Some((Grab::Document(key), _, true)) => self.drag_in_document(&key, (x, y), scene),
            Some((Grab::ColumnEdge { key, column, offset }, _, true)) => {
                self.drag_edge(&key, column, x + offset);
            }
            Some((Grab::Handle { key, from }, _, true)) => self.drag_handle(&key, from, scene),
            Some((Grab::ChatLog(key), _, true)) => {
                let part = super::chat_log::part_of(scene, &key);
                if let (Some(part), Some(selected)) = (part, &mut self.view.selected) {
                    selected.to = part.position_at(x, y);
                }
            }
            Some((Grab::Text(key), _, true)) => {
                let placed = find::placed(scene.layout, &key);
                match placed.map(|placed| &placed.parts) {
                    Some(Parts::TextArea(area)) => {
                        self.view.caret.position = area.position_at(x, y);
                        self.view.caret.scrolled_away = false;
                    }
                    Some(Parts::Terminal(part)) => self.select_up_to(part, part.position_at(x, y)),
                    _ => {}
                }
            }
            Some(_) => {}
        }
        Vec::new()
    }

    pub(super) fn mouse_up(&mut self, x: i32, y: i32, scene: Scene) -> Vec<Message> {
        self.mouse = (x, y);
        self.view.pressed = None;
        let Some(press) = self.press.take() else { return Vec::new() };
        if press.moved {
            // A click after a drag is a first one.
            self.last_click = None;
        }
        if let Some(carried) = self.view.carried.take()
            && !self.is_still_a_click(&carried, scene)
        {
            return self.drop_carried(carried, scene).into_iter().collect();
        }
        let hit = hit(scene.layout, x, y);
        let message = match press.grab {
            Grab::Row { key, index, collapses: true } if !press.moved => {
                self.choose_rows(&key, Some(index), vec![index], scene)
            }
            Grab::Widget(key) => {
                let is_over = hit.as_ref().and_then(find::key_of) == Some(&key);
                is_over.then(|| self.activate(&key, scene)).flatten()
            }
            Grab::TitleButton(button) if hit.as_ref() == Some(&button) => {
                self.press_title_button(button, scene.now_ms)
            }
            Grab::Answer(answer) if hit == Some(Hit::Answer(answer)) => self.answer(answer, scene),
            Grab::Window { id, from, resize } => self.drop_window(&id, from, resize, scene),
            Grab::Slider(key) => {
                self.slide_to_mouse(&key, scene);
                self.let_slider_go(&key, scene)
            }
            Grab::Handle { key, from } => self.drop_handle(&key, from, scene),
            Grab::ColumnEdge { key, column, .. } if press.moved => {
                self.drop_edge(&key, column, scene)
            }
            Grab::Picture(key) => self.release_picture(&key, scene),
            Grab::ChatLog(key) if !press.moved => self.click_in_chat_log(&key, scene),
            Grab::Menu { just_opened } => {
                // A popup can open right under the mouse. That is not a choice yet.
                if just_opened && !press.moved {
                    return Vec::new();
                }
                self.release_on_menu(hit, scene)
            }
            _ => None,
        };
        message.into_iter().collect()
    }

    fn release_on_menu(&mut self, hit: Option<Hit>, scene: Scene) -> Option<Message> {
        match hit {
            Some(Hit::PopupItem { index, .. }) => {
                let chosen = self.choose(scene.layout.popup.as_ref()?, index, scene);
                self.close_popup();
                chosen
            }
            // On the menu itself or on a dividing line.
            Some(Hit::Opener(_) | Hit::Blocked) => None,
            _ => {
                self.close_popup();
                None
            }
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

    fn press_in_text(
        &mut self,
        key: WidgetKey,
        position: usize,
        is_double: bool,
        mods: Mods,
        scene: Scene,
    ) {
        let extends = mods.shift && self.view.focus.as_ref() == Some(&key);
        let anchor = if extends { self.view.caret.anchor } else { position };
        let is_offered = std::mem::take(&mut self.offers_all)
            && self.view.caret == Caret { anchor: 0, ..caret_at_end() };
        let is_first = self.view.focus.as_ref() != Some(&key) || is_offered;
        self.view.focus = Some(key.clone());
        if is_first && find::selects_all(scene.desktop, &key) {
            self.view.caret = Caret { anchor: 0, ..caret_at_end() };
            return;
        }
        self.view.caret = Caret { position, anchor, scrolled_away: false };
        if is_double {
            self.select_word(scene);
        }
        self.hold(Grab::Text(key));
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
    let window = find::window_of(hit).filter(|id| scene.desktop.focused.as_deref() != Some(id));
    window.map(|id| os_message(id, "os.focus", json!({}))).into_iter().collect()
}
