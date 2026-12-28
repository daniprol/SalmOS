//! Which widget has the keyboard, and what the keys do to it.

use os_core::ui::{RECORD_KEYS, USE_SKILL};
use os_core::{ButtonKind, Interaction, Message, UiNode};
use serde_json::json;

use super::scrolling::area_of;
use super::selecting::list_of_several;
use super::{Controller, Key, Scene, find, message, os_message};
use crate::ui::agent_box::ACCEPT_SUGGESTION;
use crate::ui::layout::{CARD_DETAIL, Parts, Placed};
use crate::ui::view_state::{DESKTOP, FIX, WidgetKey};

impl Controller {
    /// The keyboard is on something in the agent box.
    pub(super) fn is_in_box(&self) -> bool {
        self.view.focus.as_ref().is_some_and(|focus| focus.window == DESKTOP)
    }

    /// Accepts the suggestion of the front window, or moves to the next widget. In the agent box it
    /// goes around from the input to the answers and buttons.
    pub(super) fn tab(&mut self, back: bool, scene: Scene) -> Option<Message> {
        if let Some(front) = find::front_window(scene.desktop)
            && let Some(ghost) = last_ghost(front)
            && !back
            && (!self.is_in_box() || self.view.is_asking())
        {
            let key = WidgetKey::new(front.id()?, ghost);
            return Some(message(scene.desktop, &key, Interaction::Click));
        }
        let front = scene.desktop.focused.as_deref();
        let boxes = scene
            .layout
            .windows
            .iter()
            .find(|boxes| boxes.first().is_some_and(|frame| front == Some(frame.window)));
        let boxes = match boxes {
            _ if self.is_in_box() => &scene.layout.agent_box,
            boxes => boxes.unwrap_or(&scene.layout.icons),
        };
        let keys: Vec<_> =
            boxes.iter().filter(|placed| can_focus(placed)).map(find::placed_key).collect();
        let at = keys.iter().position(|key| Some(key) == self.view.focus.as_ref());
        let next = match at {
            Some(at) if back => (at + keys.len() - 1) % keys.len(),
            Some(at) => (at + 1) % keys.len(),
            None if back => keys.len().saturating_sub(1),
            None => 0,
        };
        if let Some(key) = keys.get(next) {
            self.focus_on(key.clone());
            self.scroll_into_view(key, scene);
        }
        None
    }

    pub(super) fn escape(&mut self, scene: Scene) -> Option<Message> {
        if self.view.agent_box.open {
            return self.escape_box(scene.desktop);
        }
        let front = find::front_window(scene.desktop)?;
        if last_ghost(front) == Some(ACCEPT_SUGGESTION) {
            return Some(os_message(front.id()?, "os.dismiss_ghost", json!({})));
        }
        let left = self.leave_dialog(scene);
        if left.is_none() {
            self.view.focus = None;
        }
        left
    }

    /// Enter or a click on a widget that does one thing.
    pub(super) fn activate(&mut self, key: &WidgetKey, scene: Scene) -> Option<Message> {
        if key.window == DESKTOP {
            return self.press_in_box(&key.widget, scene);
        }
        let interaction = match find::node(scene.desktop, key)? {
            UiNode::Button { disabled: false, .. } if key.widget.starts_with(RECORD_KEYS) => {
                self.view.recording = Some(key.clone());
                return None;
            }
            UiNode::Button { disabled: false, .. } if key.widget.starts_with(USE_SKILL) => {
                self.start_with_skill(&key.widget[USE_SKILL.len()..], scene.desktop);
                return None;
            }
            UiNode::Button { disabled: false, .. } | UiNode::Link { .. } | UiNode::Icon { .. } => {
                Interaction::Click
            }
            UiNode::Terminal { .. } if key.widget == FIX => Interaction::Click,
            UiNode::Preview { .. } => Interaction::Click,
            UiNode::Checkbox { checked, .. } => Interaction::Toggle(!checked),
            UiNode::Select { .. } | UiNode::DateInput { .. } => {
                self.view.open = Some(key.clone());
                return None;
            }
            _ => return None,
        };
        Some(message(scene.desktop, key, interaction))
    }

    /// `extends` selects all rows up to where the key leads.
    pub(super) fn widget_key(&mut self, key: Key, extends: bool, scene: Scene) -> Option<Message> {
        if self.is_in_box() {
            let focus = self.view.focus.clone().filter(|_| key == Key::Enter)?;
            return self.activate(&focus, scene);
        }
        if self.move_between_previews(key, scene) {
            return None;
        }
        let focus = self.view.focus.clone();
        let node = focus.as_ref().and_then(|focus| find::node(scene.desktop, focus));
        let (Some(focus), Some(node)) = (focus, node) else {
            if key == Key::Enter {
                return self.press_main_button(scene);
            }
            let list = find::front_window(scene.desktop).and_then(list_of_several);
            if let Some(list) = list
                && let Some(node) = find::node(scene.desktop, &list)
            {
                self.view.focus = Some(list.clone());
                return self.row_key(key, extends, &list, node, scene);
            }
            self.scroll_window(key, scene);
            return None;
        };
        let pick = |index| Some(message(scene.desktop, &focus, Interaction::Pick(index)));
        match node {
            UiNode::Tabs { labels, selected_index, closable: true, .. } if key == Key::Delete => {
                let close = Interaction::Close(*selected_index);
                (*selected_index < labels.len()).then(|| message(scene.desktop, &focus, close))
            }
            UiNode::List { .. } | UiNode::Table { .. } | UiNode::Steps { .. } => {
                self.row_key(key, extends, &focus, node, scene)
            }
            UiNode::Radio { options: choices, selected_index, .. }
            | UiNode::Tabs { labels: choices, selected_index, .. } => {
                let index = match key {
                    Key::Enter => return self.press_main_button(scene),
                    Key::Left | Key::Up => selected_index.checked_sub(1)?,
                    Key::Right | Key::Down => selected_index + 1,
                    _ => return None,
                };
                (index < choices.len()).then(|| pick(index)).flatten()
            }
            UiNode::Slider { .. } => self.slider_key(key, &focus, scene),
            UiNode::Select { .. } | UiNode::DateInput { .. }
                if matches!(key, Key::Up | Key::Down) =>
            {
                self.activate(&focus, scene)
            }
            UiNode::Icon { .. } if focus.window.is_empty() && key != Key::Enter => {
                self.move_between_icons(key, &focus, scene);
                None
            }
            _ if key == Key::Enter => self.activate(&focus, scene),
            _ => {
                self.scroll_window(key, scene);
                None
            }
        }
    }

    /// Arrow keys choose another row of a list or table, and Enter opens the chosen one.
    fn row_key(
        &mut self,
        key: Key,
        extends: bool,
        list: &WidgetKey,
        node: &UiNode,
        scene: Scene,
    ) -> Option<Message> {
        let last = find::row_count(node).checked_sub(1)?;
        let selected = find::keyboard_row(node);
        let part = match &find::placed(scene.layout, list)?.parts {
            Parts::Rows(part) => part,
            _ => return None,
        };
        let row_h = part.rows.first()?.1.h.max(1);
        let page = (part.view.h / row_h).max(1);
        let index = match (key, selected) {
            (Key::Enter, _) => {
                let open = Interaction::Open(selected?);
                return Some(message(scene.desktop, list, open));
            }
            (Key::Home, _) | (Key::Down | Key::PageDown, None) => 0,
            (Key::End, _) | (Key::Up | Key::PageUp, None) => last,
            (Key::Up, Some(at)) => at.saturating_sub(1),
            (Key::Down, Some(at)) => at + 1,
            (Key::PageUp, Some(at)) => at.saturating_sub(page as usize),
            (Key::PageDown, Some(at)) => at + page as usize,
            _ => return None,
        }
        .min(last);
        if let Some(area) = area_of(scene, list) {
            let top = index as i32 * row_h;
            let offset = area.offset.min(top).max(top + row_h - page * row_h);
            self.scroll_to(list.clone(), offset, scene);
        }
        self.go_to_row(list, index, extends, scene)
    }

    fn move_between_icons(&mut self, key: Key, focus: &WidgetKey, scene: Scene) {
        let icons = &scene.desktop.icons;
        let at = icons.iter().position(|icon| icon.id() == Some(&focus.widget)).unwrap_or(0);
        // The icons of the first column. With only one column, Left and Right go on in it.
        let slots = &scene.layout.icon_slots;
        let in_column = slots.iter().take_while(|slot| slot.x == slots[0].x).count();
        let across = if in_column < icons.len() { in_column.max(1) } else { 1 };
        let next = match key {
            Key::Up => at.saturating_sub(1),
            Key::Down => at + 1,
            Key::Left => at.checked_sub(across).unwrap_or(at),
            // The last column can be shorter.
            Key::Right if at / across < (icons.len() - 1) / across => {
                (at + across).min(icons.len() - 1)
            }
            Key::Right => at + usize::from(across == 1),
            _ => at,
        };
        if let Some(id) = icons.get(next).and_then(UiNode::id) {
            self.view.focus = Some(WidgetKey::new("", id));
        }
    }
}

/// The last suggestion in a window. The agent's own one comes after those of the app.
fn last_ghost(window: &UiNode) -> Option<&str> {
    match window {
        UiNode::Button { id, kind: ButtonKind::Ghost, disabled: false, .. } => Some(id),
        _ => window.children().into_iter().rev().find_map(last_ghost),
    }
}

/// Nobody writes in the details of a question.
fn can_focus(placed: &Placed) -> bool {
    let is_detail = placed.window == DESKTOP && placed.id() == Some(CARD_DETAIL);
    !is_detail
        && matches!(
            &*placed.node,
            UiNode::Button { disabled: false, .. }
                | UiNode::Link { .. }
                | UiNode::Input { .. }
                | UiNode::Checkbox { .. }
                | UiNode::Radio { .. }
                | UiNode::Select { .. }
                | UiNode::DateInput { .. }
                | UiNode::Slider { .. }
                | UiNode::List { .. }
                | UiNode::Table { .. }
                | UiNode::Steps { .. }
                | UiNode::Feed { .. }
                | UiNode::Document { .. }
                | UiNode::Tabs { .. }
                | UiNode::Icon { .. }
                | UiNode::Terminal { .. }
                | UiNode::Preview { .. }
        )
}
