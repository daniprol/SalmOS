//! Selecting several rows of a list or table. The app holds the selection. Here is what clicks and keys
//! make of it, and the row from which Shift goes on.
//!
//! The next click can come before the app has answered the last one. Until then [`Chosen`] keeps the
//! selection on this screen, like the text that a person types.

use std::borrow::Cow;

use os_core::{Desktop, Interaction, Message, UiNode};

use super::mouse::Grab;
use super::{Controller, Key, Mods, PATIENCE_MS, Scene, find, message};
use crate::ui::context_menu::menu_of;
use crate::ui::view_state::WidgetKey;

/// The selection as this person made it.
pub struct Chosen {
    key: WidgetKey,
    /// Shift selects from here.
    anchor: usize,
    index: Option<usize>,
    selected: Vec<usize>,
    /// What the desktop had when we last looked.
    seen: Vec<usize>,
    /// What we sent and did not see in the desktop yet, oldest first.
    waiting: Vec<Vec<usize>>,
    at_ms: u64,
}

impl Controller {
    /// Shows a selection that the desktop does not have yet. When the app chose something else, or takes
    /// too long, the app is right.
    pub(super) fn with_chosen_rows<'d>(
        &mut self,
        mut desktop: Cow<'d, Desktop>,
        now_ms: u64,
    ) -> Cow<'d, Desktop> {
        let Some(chosen) = &mut self.chosen else { return desktop };
        let node = find::node(&desktop, &chosen.key);
        let Some((node, now)) = node.and_then(|node| Some((node, find::selected_rows(node)?)))
        else {
            self.chosen = None;
            return desktop;
        };
        let (now, count) = (sorted(now), find::row_count(node));
        if now != chosen.seen {
            match chosen.waiting.iter().position(|sent| *sent == now) {
                Some(index) => drop(chosen.waiting.drain(..=index)),
                None => chosen.waiting.clear(),
            }
            chosen.seen = now;
        }
        if now_ms >= chosen.at_ms + PATIENCE_MS || chosen.selected.iter().any(|row| *row >= count) {
            chosen.waiting.clear();
        }
        if chosen.waiting.is_empty() {
            // Shift goes on from our row only as long as the selection is ours.
            if chosen.seen != chosen.selected {
                self.chosen = None;
            }
            return desktop;
        }
        let windows = desktop.to_mut().windows.iter_mut();
        for window in windows.filter(|window| window.id() == Some(&chosen.key.window)) {
            if let Some(
                UiNode::List { selected, selected_index, .. }
                | UiNode::Table { selected, selected_index, .. },
            ) = find::list_mut(window, &chosen.key.widget)
            {
                *selected = Some(chosen.selected.clone());
                *selected_index = chosen.index;
            }
        }
        desktop
    }

    pub(super) fn is_choosing(&self) -> bool {
        self.chosen.as_ref().is_some_and(|chosen| !chosen.waiting.is_empty())
    }

    /// A click on a row. `None` for a list in which only one row can be selected.
    pub(super) fn press_on_row(
        &mut self,
        key: &WidgetKey,
        index: usize,
        is_double: bool,
        mods: Mods,
        scene: Scene,
    ) -> Option<Vec<Message>> {
        let node = find::node(scene.desktop, key)?;
        let now = sorted(find::selected_rows(node)?);
        if is_double && !mods.ctrl && !mods.shift {
            return Some(vec![message(scene.desktop, key, Interaction::Open(index))]);
        }
        let is_selected = now.contains(&index);
        if is_selected && !mods.ctrl && !mods.shift {
            // The other rows stay selected until we know that this is no drag.
            self.hold(Grab::Row { key: key.clone(), index, collapses: true });
            return Some(Vec::new());
        }
        let anchor = if mods.shift { self.anchor_of(key, node).unwrap_or(index) } else { index };
        let range = anchor.min(index)..=anchor.max(index);
        let selected: Vec<usize> = match (mods.ctrl, mods.shift) {
            (true, true) => sorted(&now.iter().copied().chain(range).collect::<Vec<_>>()),
            (false, true) => range.collect(),
            (true, false) if is_selected => now.into_iter().filter(|row| *row != index).collect(),
            (true, false) => sorted(&[now, vec![index]].concat()),
            (false, false) => vec![index],
        };
        if selected.contains(&index) {
            self.hold(Grab::Row { key: key.clone(), index, collapses: false });
        }
        Some(self.choose_from(key, anchor, Some(index), selected, scene).into_iter().collect())
    }

    /// `index` is the row that was clicked. Shift goes on from there.
    pub(super) fn choose_rows(
        &mut self,
        key: &WidgetKey,
        index: Option<usize>,
        selected: Vec<usize>,
        scene: Scene,
    ) -> Option<Message> {
        self.choose_from(key, index.unwrap_or(0), index, selected, scene)
    }

    /// A row that is not selected becomes the only one before its menu opens.
    pub(super) fn choose_row_for_menu(
        &mut self,
        key: &WidgetKey,
        index: usize,
        scene: Scene,
    ) -> Option<Message> {
        let node = find::node(scene.desktop, key)?;
        match find::selected_rows(node) {
            Some(rows) if rows.contains(&index) => None,
            Some(_) => self.choose_rows(key, Some(index), vec![index], scene),
            None => (find::keyboard_row(node) != Some(index))
                .then(|| message(scene.desktop, key, Interaction::Pick(index))),
        }
    }

    /// Up, Down and the like: `index` is the row where they lead. With Shift all rows up to there are
    /// selected.
    pub(super) fn go_to_row(
        &mut self,
        key: &WidgetKey,
        index: usize,
        extends: bool,
        scene: Scene,
    ) -> Option<Message> {
        let node = find::node(scene.desktop, key)?;
        if find::selected_rows(node).is_none() {
            return Some(message(scene.desktop, key, Interaction::Pick(index)));
        }
        let anchor = self.anchor_of(key, node).filter(|_| extends).unwrap_or(index);
        let rows = (anchor.min(index)..=anchor.max(index)).collect();
        self.choose_from(key, anchor, Some(index), rows, scene)
    }

    /// Ctrl+A and Escape, when no text has the keyboard. `None` when they mean something else.
    pub(super) fn selection_key(
        &mut self,
        key: Key,
        mods: Mods,
        scene: Scene,
    ) -> Option<Vec<Message>> {
        let is_all = key == Key::Char('a') && mods.ctrl && !mods.shift && !mods.alt;
        let is_none = key == Key::Escape && !self.view.agent_box.open;
        if !is_all && !is_none {
            return None;
        }
        let front = find::front_window(scene.desktop)?;
        // Escape leaves an input. Everything is selected also after a click on a button of the window.
        let is_meant = |key: &&WidgetKey| {
            is_none || find::node(scene.desktop, key).and_then(find::selected_rows).is_some()
        };
        let list = match self.view.focus.as_ref().filter(is_meant) {
            Some(focus) => focus.clone(),
            None => list_of_several(front)?,
        };
        let node = find::node(scene.desktop, &list)?;
        let now = find::selected_rows(node)?;
        let (index, rows) = if is_all {
            (Some(find::keyboard_row(node).unwrap_or(0)), (0..find::row_count(node)).collect())
        } else {
            // In a dialog Escape leaves it.
            let is_dialog = matches!(front, UiNode::Window { modal: true, .. });
            if now.is_empty() || is_dialog {
                return None;
            }
            (None, Vec::new())
        };
        let index = index.filter(|_| !rows.is_empty());
        Some(self.choose_rows(&list, index, rows, scene).into_iter().collect())
    }

    /// The first list or table of a window that has a menu.
    pub(super) fn list_with_menu(&self, window: &str, scene: Scene) -> Option<WidgetKey> {
        let node = find::window(scene.desktop, window)?;
        let has_menu = |list: &UiNode| {
            list.id().is_some_and(|id| menu_of(scene.desktop, window, id).is_some())
        };
        Some(WidgetKey::new(window, find::list_where(node, &has_menu)?))
    }

    fn anchor_of(&self, key: &WidgetKey, node: &UiNode) -> Option<usize> {
        let chosen = self.chosen.as_ref().filter(|chosen| chosen.key == *key);
        chosen.map(|chosen| chosen.anchor).or_else(|| find::keyboard_row(node))
    }

    fn choose_from(
        &mut self,
        key: &WidgetKey,
        anchor: usize,
        index: Option<usize>,
        selected: Vec<usize>,
        scene: Scene,
    ) -> Option<Message> {
        let node = find::node(scene.desktop, key)?;
        let now = sorted(find::selected_rows(node)?);
        let is_same = now == selected && (index.is_none() || index == find::keyboard_row(node));
        let before = self.chosen.take().filter(|chosen| chosen.key == *key);
        let (seen, mut waiting) = match before {
            Some(before) if !before.waiting.is_empty() => (before.seen, before.waiting),
            _ => (now.clone(), Vec::new()),
        };
        if now != selected {
            waiting.push(selected.clone());
        }
        let at_ms = scene.now_ms;
        let (key, rows) = (key.clone(), selected.clone());
        let sent = message(scene.desktop, &key, Interaction::Choose { index, selected });
        self.chosen = Some(Chosen { key, anchor, index, selected: rows, seen, waiting, at_ms });
        (!is_same).then_some(sent)
    }
}

/// In order, each one once.
fn sorted(rows: &[usize]) -> Vec<usize> {
    let mut rows = rows.to_vec();
    rows.sort_unstable();
    rows.dedup();
    rows
}

/// The first list or table of a window where a person can select several rows. The keyboard is for it when
/// nothing else has it.
pub(super) fn list_of_several(window: &UiNode) -> Option<WidgetKey> {
    let several = |node: &UiNode| find::selected_rows(node).is_some();
    Some(WidgetKey::new(window.id()?, find::list_where(window, &several)?))
}
