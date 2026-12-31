//! The agent box: its ground, and the chips that say what a request is about.

use os_core::{ButtonKind, Mode, UiNode, tr};
use os_look::canvas::rect;
use os_look::icons;
use os_look::widgets::Stage;

use super::Painter;
use super::steps::sign_of;
use crate::ui::agent_box::{FOUND, number_of};
use crate::ui::font::text_width;
use crate::ui::icons::{app_picture, sign};
use crate::ui::layout::{BoxPart, Placed, TalkPart};
use crate::ui::mode::mode_of_row;
use crate::ui::rect::Rect;
use crate::ui::with_other::WITH;

impl Painter<'_> {
    pub(super) fn agent_box(&mut self, placed: &Placed, part: &BoxPart) {
        let theme = self.ui.theme;
        self.ui.canvas.skin(placed.rect.into(), &theme.agent_box);
        for (spark, failed) in &part.sparks {
            let (icon, ink) =
                if *failed { ("triangle-alert", theme.warn) } else { ("sparkles", theme.agent) };
            self.ui.icon(icon, (*spark).into(), ink);
        }
        if let Some((sign, stage)) = part.work {
            self.ui.stage(sign.into(), sign_of(stage, self.view.beat), theme.agent_box.ink);
        }
        self.talk(&part.talk);
        if let Some((ground, place, icon)) = part.card {
            let look = theme.question();
            self.ui.canvas.skin(ground.into(), &look);
            self.ui.icon(sign(icon), place.into(), look.ink);
        }
        if let Some(line) = part.line {
            self.ui.rule(line.x as f32, line.y as f32, line.w as f32);
        }
        if let Some(scroll) = &part.scroll {
            self.scrollbar(scroll);
        }
        if let Some((input, key)) = part.input {
            self.ui.field(input.into(), self.view.is_asking());
            self.ui.key(key.into(), tr("key|Enter"));
            let word = Rect { x: key.x - 6, w: 0, ..key };
            self.ui.canvas.label(word.into(), part.enter, theme.small, theme.dim, 1.0);
        }
    }

    /// Behind the texts of the conversation, which come later as widgets.
    fn talk(&mut self, talk: &TalkPart) {
        let theme = self.ui.theme;
        let bubble_look = theme.said();
        self.ui.canvas.clip(talk.clip.into(), [0.0; 4]);
        for bubble in &talk.bubbles {
            self.ui.canvas.skin((*bubble).into(), &bubble_look);
        }
        for (sign, stage) in &talk.signs {
            let ink = if *stage == Stage::Failed { theme.warn } else { theme.dim };
            self.ui.stage((*sign).into(), *stage, ink);
        }
        self.ui.canvas.unclip();
    }

    /// Opens the conversation upwards, or closes it.
    pub(super) fn grow_button(&mut self, placed: &Placed) {
        let theme = self.ui.theme;
        let state = self.state(placed, false, false);
        let look = theme.tool.get(state);
        self.ui.canvas.skin(placed.rect.into(), look);
        let icon = if self.view.agent_box.is_grown { "chevron-down" } else { "chevron-up" };
        self.ui.icon(icon, placed.rect.into(), theme.agent_box.ink);
    }

    /// A result of the search, the row that asks the agent, or an idea.
    pub(super) fn found_row(&mut self, placed: &Placed) {
        let UiNode::Button { id, label, icon, active, kind, tip, .. } = &*placed.node else {
            return;
        };
        let theme = self.ui.theme;
        let (mut ink, mut dim) = (theme.agent_box.ink, theme.dim);
        if *active {
            self.ui.canvas.skin(placed.rect.into(), &theme.menu_on);
            (ink, dim) = (theme.menu_on.ink, theme.menu_on.ink.alpha(75));
        } else if self.is_hovered(placed) {
            self.ui.canvas.skin(placed.rect.into(), &theme.hover);
        }
        let Rect { x, y, w, h } = placed.rect;
        let size = theme.small_icon();
        let icon_y = (y as f32 + (h as f32 - size) / 2.0).round();
        let icon_x = x as f32 + 8.0;
        let found = number_of(FOUND, id).and_then(|index| self.view.agent_box.found.get(index));
        match (found, icon) {
            (Some(_), Some(icon)) => {
                let on = active.then_some(&theme.menu_on);
                self.ui.small_picture(app_picture(*icon), icon_x, icon_y, size, on);
            }
            _ => {
                let ink = if *active { ink } else { theme.agent };
                icons::tool(self.ui.canvas, theme, "sparkles", icon_x, icon_y, size, ink);
            }
        }
        let detail = match found {
            Some(found) => &found.detail,
            None if *kind == ButtonKind::Plain => tr("How to connect one"),
            // What an idea asks the agent.
            None => tip,
        };
        let left = x + size as i32 + 18;
        let room = x + w - 10 - left;
        // The name comes first. The detail gets what is left.
        let wanted = text_width(theme.body, label) + 1;
        let label_w = if detail.is_empty() { room } else { wanted.min(room * 2 / 3) };
        let word = Rect::new(left, y, label_w, h);
        self.ui.canvas.label_cut(word.into(), label, theme.body, ink, 0.0);
        let rest = Rect::new(left + label_w + 14, y, room - label_w - 14, h);
        self.ui.canvas.label_cut(rest.into(), detail, theme.small, dim, 1.0);
    }

    pub(super) fn mode_button(&mut self, placed: &Placed) {
        let UiNode::Button { label, active, .. } = &*placed.node else { return };
        let is_loud = label == Mode::Yolo.name();
        self.ui.mode(placed.rect.into(), label, is_loud, *active);
        if self.is_focused(placed) {
            self.ui.focus(placed.rect.into(), self.ui.theme.chip.radius[0]);
        }
    }

    /// A mode that can be chosen, with what it means.
    pub(super) fn mode_row(&mut self, placed: &Placed) {
        let UiNode::Button { id, label, icon, active, tip, .. } = &*placed.node else { return };
        let theme = self.ui.theme;
        let (mut ink, mut dim) = (theme.agent_box.ink, theme.dim);
        if *active {
            self.ui.canvas.skin(placed.rect.into(), &theme.menu_on);
            (ink, dim) = (theme.menu_on.ink, theme.menu_on.ink.alpha(75));
        } else if self.is_hovered(placed) {
            self.ui.canvas.skin(placed.rect.into(), &theme.hover);
        }
        if self.is_focused(placed) {
            self.ui.focus(placed.rect.into(), theme.hover.radius[0]);
        }
        let Rect { x, y, w, h } = placed.rect;
        let size = theme.small_icon();
        let icon_y = (y as f32 + (h as f32 - size) / 2.0).round();
        let icon = icon.map_or("lock", sign);
        icons::tool(self.ui.canvas, theme, icon, x as f32 + 8.0, icon_y, size, ink);
        let left = x + size as i32 + 18;
        let word = Rect::new(left, y, w - size as i32 - 28, h);
        self.ui.canvas.label_cut(word.into(), label, theme.strong, ink, 0.0);
        if let Some(mode) = mode_of_row(id) {
            let widest = Mode::ALL.map(|mode| text_width(theme.strong, tr(mode.name())));
            let left = left + widest.into_iter().max().unwrap_or(0) + 12;
            let rest = Rect::new(left, y, x + w - 6 - left, h);
            self.ui.canvas.label_cut(rest.into(), mode.about(), theme.small, dim, 0.0);
        } else if id.starts_with(WITH) {
            let left = left + text_width(theme.strong, label) + 12;
            let rest = Rect::new(left, y, x + w - 6 - left, h);
            self.ui.canvas.label_cut(rest.into(), tip, theme.small, dim, 0.0);
        }
    }

    /// The window or the widget that a request is about. A click on it drops it.
    pub(super) fn chip(&mut self, placed: &Placed) {
        let UiNode::Button { label, icon, kind, .. } = &*placed.node else { return };
        let theme = self.ui.theme;
        let Rect { x, y, w, h } = placed.rect;
        let (x, y, w, h) = (x as f32, y as f32, w as f32, h as f32);
        let is_everything = *kind == ButtonKind::Plain;
        if is_everything {
            let word = rect(x, y, w, h);
            let ink = if self.is_hovered(placed) { theme.text } else { theme.dim };
            self.ui.canvas.label_cut(word, label, theme.small, ink, 0.0);
            return;
        }
        self.ui.canvas.skin(placed.rect.into(), &theme.chip);
        let ink = theme.chip.ink;
        let mut left = x + 10.0;
        if let Some(icon) = icon {
            let size = theme.small_icon();
            let y = y + ((h - size) / 2.0).round();
            icons::picture(self.ui.canvas, theme, app_picture(*icon), x + 7.0, y, size);
            left = x + size + 12.0;
        }
        let word = rect(left, y, x + w - 22.0 - left, h);
        self.ui.canvas.label_cut(word, label, theme.small, ink, 0.0);
        let cross = if self.is_hovered(placed) { ink } else { ink.alpha(70) };
        icons::tool(
            self.ui.canvas,
            theme,
            "x",
            x + w - 18.0,
            y + (h / 2.0).round() - 6.0,
            12.0,
            cross,
        );
    }
}
