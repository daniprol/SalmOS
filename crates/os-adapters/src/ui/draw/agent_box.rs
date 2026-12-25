//! The agent box: its ground, and the chips that say what a request is about.

use os_core::{ButtonKind, UiNode};
use os_look::canvas::rect;
use os_look::icons;
use os_look::widgets::SMALL_ICON;

use super::Painter;
use crate::ui::icons::app_picture;
use crate::ui::layout::{BoxPart, Placed};
use crate::ui::rect::Rect;

impl Painter<'_> {
    pub(super) fn agent_box(&mut self, placed: &Placed, part: &BoxPart) {
        let theme = self.ui.t;
        self.ui.c.skin(placed.rect.into(), &theme.agent_box);
        for (spark, failed) in &part.sparks {
            let (icon, ink) =
                if *failed { ("triangle-alert", theme.warn) } else { ("sparkles", theme.agent) };
            self.ui.icon(icon, (*spark).into(), ink);
        }
        if let Some(line) = part.line {
            self.ui.rule(line.x as f32, line.y as f32, line.w as f32);
        }
        if let Some(scroll) = &part.scroll {
            self.scrollbar(scroll);
        }
        if let Some((input, key)) = part.input {
            self.ui.field(input.into(), self.view.is_asking());
            self.ui.key(key.into(), "Enter");
        }
    }

    /// The window or the widget that a request is about. A click on it drops it.
    pub(super) fn chip(&mut self, placed: &Placed) {
        let UiNode::Button { label, icon, kind, .. } = &*placed.node else { return };
        let theme = self.ui.t;
        let Rect { x, y, w, h } = placed.rect;
        let (x, y, w, h) = (x as f32, y as f32, w as f32, h as f32);
        let is_everything = *kind == ButtonKind::Plain;
        if is_everything {
            let word = rect(x, y, w, h);
            let ink = if self.is_hovered(placed) { theme.text } else { theme.dim };
            self.ui.c.label_cut(word, label, theme.small, ink, 0.0);
            return;
        }
        self.ui.c.skin(placed.rect.into(), &theme.chip);
        let ink = theme.chip.ink;
        let mut left = x + 10.0;
        if let Some(icon) = icon {
            let y = y + ((h - SMALL_ICON) / 2.0).round();
            icons::picture(self.ui.c, theme, app_picture(*icon), x + 7.0, y, SMALL_ICON);
            left = x + 28.0;
        }
        let word = rect(left, y, x + w - 22.0 - left, h);
        self.ui.c.label_cut(word, label, theme.small, ink, 0.0);
        let cross = if self.is_hovered(placed) { ink } else { ink.a(70) };
        icons::tool(self.ui.c, theme, "x", x + w - 18.0, y + (h / 2.0).round() - 6.0, 12.0, cross);
    }

    /// What is behind the suggestion at the corner of a window, so that it can be read above
    /// anything.
    pub(super) fn suggestion_ground(&mut self, place: Rect) {
        let theme = self.ui.t;
        let mut ground = theme.menu.clone();
        ground.radius = theme.ghost.radius;
        self.ui.c.skin(place.into(), &ground);
    }
}
