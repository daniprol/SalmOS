//! Dragging: rows onto a row that takes them or to another window (see [`super::handing`]), and icons to another place among the icons.

use std::borrow::Cow;

use os_core::{Desktop, Interaction, Message, UiNode};
use serde_json::json;

use super::handing::{label_of, rows_in_hand};
use super::{Controller, PATIENCE_MS, Scene, find, message, os_message};
use crate::ui::hit::{Hit, hit};
use crate::ui::layout::{is_icon_of, window_of_button};
use crate::ui::rect::Rect;
use crate::ui::view_state::{Cargo, Carried, DESKTOP, WidgetKey};

/// So far beside the dock an icon still belongs to it.
const BESIDE_DOCK: i32 = 40;

/// An icon that was let go at a new place, until the desktop has it there.
pub struct MovedIcon {
    id: String,
    to: usize,
    /// The icons as they were.
    before: Vec<String>,
    at_ms: u64,
}

impl Controller {
    pub(super) fn carry_rows(&mut self, key: &WidgetKey, index: usize, scene: Scene) {
        let (x, y) = self.mouse;
        let node = find::node(scene.desktop, key);
        let rows = node.and_then(|node| rows_in_hand(node, index));
        let (Some(node), Some(rows)) = (node, rows) else { return };
        let target = match hit(scene.layout, x, y) {
            Some(Hit::Item { key: onto, index: row }) if onto.window == key.window => {
                let takes = find::node(scene.desktop, &onto).is_some_and(|it| takes(it, row));
                let is_itself = onto == *key && rows.contains(&row);
                (takes && !is_itself).then_some((onto, row))
            }
            _ => None,
        };
        let label = label_of(node, index);
        self.hold_rows(key, &rows, scene);
        let what = Cargo::Rows { from: key.clone(), rows, label, target };
        self.view.hovered_item = None;
        self.view.carried = Some(Carried { at: (x, y), what });
    }

    /// `start` is where the mouse went down.
    pub(super) fn carry_icon(&mut self, key: &WidgetKey, start: (i32, i32), scene: Scene) {
        let mut icons = scene.desktop.icons.iter().filter_map(UiNode::id);
        let window = find::node(scene.desktop, key).and_then(window_of_button);
        let is_it =
            |id: &&str| *id == key.widget || window.is_some_and(|window| is_icon_of(id, window));
        // The window of an app without an icon has no place to go.
        let Some(id) = icons.find(is_it) else { return };
        let hold = match &self.view.carried {
            Some(Carried { what: Cargo::Icon { hold, .. }, .. }) => *hold,
            _ => match find::placed(scene.layout, key) {
                Some(placed) => (start.0 - placed.rect.x, start.1 - placed.rect.y),
                None => return,
            },
        };
        let what = Cargo::Icon { id: id.into(), hold, to: self.place_for_icon(scene) };
        self.view.hovered = None;
        self.view.carried = Some(Carried { at: self.mouse, what });
    }

    /// The place closest to the mouse, on the desktop or in the dock. `None` over everything else.
    fn place_for_icon(&self, scene: Scene) -> Option<usize> {
        let (x, y) = self.mouse;
        let is_there = match scene.layout.dock.first() {
            Some(dock) => {
                (dock.rect.y - BESIDE_DOCK..=dock.rect.bottom() + BESIDE_DOCK).contains(&y)
            }
            None => match hit(scene.layout, x, y) {
                None => scene.layout.area.contains(x, y),
                Some(hit) => matches!(hit, Hit::Icon(_)),
            },
        };
        let slots = scene.layout.icon_slots.iter().enumerate().filter(|_| is_there);
        let distance = |slot: &Rect| {
            let (dx, dy) = (slot.x + slot.w / 2 - x, slot.y + slot.h / 2 - y);
            i64::from(dx) * i64::from(dx) + i64::from(dy) * i64::from(dy)
        };
        slots.min_by_key(|(_, slot)| distance(slot)).map(|(index, _)| index)
    }

    /// The hand shook a little on an icon in the dock.
    pub(super) fn is_still_a_click(&self, carried: &Carried, scene: Scene) -> bool {
        let Cargo::Icon { id, to, .. } = &carried.what else { return false };
        !scene.layout.dock.is_empty() && to.is_some() && *to == position(scene.desktop, id)
    }

    pub(super) fn drop_carried(&mut self, carried: Carried, scene: Scene) -> Vec<Message> {
        let held = self.view.held.take();
        match carried.what {
            Cargo::Rows { from, rows, target, .. } => match (target, held) {
                (Some((onto, index)), _) => {
                    let drop = Interaction::Drop { index, from: from.widget };
                    vec![message(scene.desktop, &onto, drop)]
                }
                (None, Some(held)) => self.drop_rows(&from, &rows, held, scene),
                (None, None) => Vec::new(),
            },
            Cargo::Icon { id, to, .. } => {
                let to = to.filter(|to| Some(*to) != position(scene.desktop, &id));
                let Some(to) = to else { return Vec::new() };
                let pin = os_message(DESKTOP, "os.pin", json!({ "arg": id, "at": to }));
                let before = ids(scene.desktop);
                self.moved_icon = Some(MovedIcon { id, to, before, at_ms: scene.now_ms });
                vec![pin]
            }
        }
    }

    /// Escape, or something came in between.
    pub(super) fn drop_nothing(&mut self) {
        if self.view.carried.take().is_some() {
            self.view.held = None;
            self.press = None;
        }
    }

    /// What is carried can be gone, or the app selected something else.
    pub(super) fn follow_carried(&mut self, desktop: &Desktop) {
        let is_there = match self.view.carried.as_ref().map(|carried| &carried.what) {
            Some(Cargo::Rows { from, rows, label, .. }) => {
                find::node(desktop, from).is_some_and(|node| match find::selected_rows(node) {
                    Some(selected) => selected == rows,
                    None => rows.iter().any(|row| label_of(node, *row) == *label),
                })
            }
            Some(Cargo::Icon { id, .. }) => position(desktop, id).is_some(),
            None => return,
        };
        if !is_there {
            self.drop_nothing();
        }
    }

    /// The icon stays where it was let go until the desktop has it there.
    pub(super) fn with_moved_icon<'d>(
        &mut self,
        mut desktop: Cow<'d, Desktop>,
        now_ms: u64,
    ) -> Cow<'d, Desktop> {
        let Some(moved) = &self.moved_icon else { return desktop };
        let is_waiting = ids(&desktop) == moved.before && now_ms < moved.at_ms + PATIENCE_MS;
        match position(&desktop, &moved.id).filter(|_| is_waiting) {
            Some(from) => {
                let icons = &mut desktop.to_mut().icons;
                let icon = icons.remove(from);
                icons.insert(moved.to.min(icons.len()), icon);
            }
            None => self.moved_icon = None,
        }
        desktop
    }
}

fn takes(node: &UiNode, row: usize) -> bool {
    match node {
        UiNode::List { drops, .. } | UiNode::Table { drops, .. } => drops.contains(&row),
        _ => false,
    }
}

fn ids(desktop: &Desktop) -> Vec<String> {
    desktop.icons.iter().filter_map(UiNode::id).map(String::from).collect()
}

fn position(desktop: &Desktop, icon: &str) -> Option<usize> {
    desktop.icons.iter().position(|it| it.id() == Some(icon))
}
