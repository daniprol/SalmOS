//! The bar at the edge of the screen and the dock, with the Ask button that only the OS can draw.

use os_core::{IconName, UiNode};
use os_look::canvas::rect;
use os_look::text::shorten;
use os_look::theme::State;
use os_look::widgets::{Task, bar_boxes};

use super::Painter;
use crate::ui::agent_box::{
    ASK, ASK_ROW, FILE, FILES, FOUND, GO_ON, GROW, IDEA, LEAVE_FULL_SCREEN, MAKING, WIDGET, WINDOW,
    number_of,
};
use crate::ui::icons::{app_picture, sign};
use crate::ui::layout::{Parts, Placed, is_window_button, window_of_button};
use crate::ui::mode::{BOX_UNDO_YOLO, MODE};
use crate::ui::on_copy::{COPY, DROP_COPY};
use crate::ui::with_other::WITH;

/// The width of a name above the dock.
const MOST_TIP: f32 = 320.0;

impl Painter<'_> {
    pub(super) fn bar_ground(&mut self, placed: &Placed) {
        // The menus of a window are on its face.
        if placed.window.is_empty() {
            self.ui.bar(placed.rect.into());
        }
    }

    pub(super) fn start(&mut self, placed: &Placed, label: &str) {
        let state = self.state(placed, false, self.is_open(placed));
        self.ui.start(placed.rect.into(), label, state);
    }

    /// The window in front, on a bar without window buttons.
    pub(super) fn front_title(&mut self, placed: &Placed, title: &str) {
        let theme = self.ui.theme;
        self.ui.canvas.label_cut(placed.rect.into(), title, theme.strong, theme.bar.ink, 0.0);
    }

    pub(super) fn bar_button(&mut self, placed: &Placed) {
        let UiNode::Button { label, icon, active, disabled, kind, .. } = &*placed.node else {
            return;
        };
        let rect = placed.rect.into();
        let state = self.state(placed, *disabled, *active);
        if is_window_button(&placed.node) {
            let task = Task {
                icon: app_picture(icon.unwrap_or(IconName::File)),
                title: label,
                front: *active,
                away: *kind == os_core::ButtonKind::Plain,
                news: self.has_news(&placed.node),
                waiting: self.waiting(&placed.node),
            };
            // The line of some themes is at the lower edge of the bar.
            let bar = bar_boxes(self.ui.theme, self.ui.canvas.w, self.ui.canvas.h).bar;
            return self.ui.task(rect, bar, task, state);
        }
        match icon {
            Some(icon) if label.is_empty() => {
                self.ui.bar_icon(rect, sign(*icon), state);
            }
            _ => self.button(placed),
        }
    }

    /// Whether an agent finished something in the window of this button, and nobody looked yet.
    fn has_news(&self, button: &UiNode) -> bool {
        let window = window_of_button(button);
        self.view.unread.iter().any(|unread| Some(unread.window.as_str()) == window)
    }

    /// How many new things wait in the window of this button, such as mails.
    fn waiting(&self, button: &UiNode) -> usize {
        window_of_button(button).and_then(|id| self.news.get(id)).copied().unwrap_or_default()
    }

    /// The OS's own buttons: Ask, and those in the agent box.
    pub(super) fn box_button(&mut self, placed: &Placed) {
        let UiNode::Button { id, label, active, kind, .. } = &*placed.node else { return };
        match id.as_str() {
            ASK => {
                let is_loud = *kind == os_core::ButtonKind::Fix;
                let state = self.state(placed, false, *active);
                let key = if let Parts::Ask(key) = &placed.parts { key.as_str() } else { "" };
                self.ui.ask(placed.rect.into(), label, key, is_loud, state);
            }
            WINDOW | WIDGET | MAKING | DROP_COPY | WITH | FILES => self.chip(placed),
            id if number_of(FILE, id).is_some() => self.chip(placed),
            GROW => self.grow_button(placed),
            LEAVE_FULL_SCREEN => {
                let state = self.state(placed, false, false);
                self.ui.bar_icon(placed.rect.into(), "minimize-2", state);
            }
            MODE => self.mode_button(placed),
            // The rows below the mode, such as `box.mode:auto` and `box.copy:3`.
            id if id == BOX_UNDO_YOLO || [MODE, COPY, WITH].iter().any(|it| id.starts_with(it)) => {
                self.mode_row(placed)
            }
            id if [ASK_ROW, GO_ON].contains(&id)
                || number_of(IDEA, id).is_some()
                || id.starts_with(FOUND) =>
            {
                self.found_row(placed)
            }
            _ => self.button(placed),
        }
    }

    pub(super) fn dock_icon(&mut self, placed: &Placed, node: &UiNode) {
        let (icon, runs) = match node {
            UiNode::Button { icon, .. } => (icon.unwrap_or(IconName::File), true),
            UiNode::Icon { name, .. } => (*name, false),
            _ => return,
        };
        let state = self.state(placed, false, false);
        let task = Task {
            icon: app_picture(icon),
            title: "",
            front: false,
            away: false,
            news: self.has_news(node),
            waiting: self.waiting(node),
        };
        if self.is_focused(placed) {
            self.ui.dock_chosen(placed.rect.into());
        }
        self.ui.dock_icon(placed.rect.into(), task, runs, state);
        if let (State::Hover, UiNode::Icon { label, .. }) = (state, node) {
            // Icons in the dock have no name below them.
            let theme = self.ui.theme;
            // The name of a file can be long.
            let label = shorten(label, theme.small, MOST_TIP);
            let (w, h) = (theme.tip_w(&label), theme.tip_h());
            let x = placed.rect.x as f32 + (placed.rect.w as f32 - w) / 2.0;
            let x = x.min(self.ui.canvas.w - w - 4.0).max(4.0);
            self.ui.tip(rect(x.round(), placed.rect.y as f32 - h - 8.0, w, h), &label);
        }
    }
}
