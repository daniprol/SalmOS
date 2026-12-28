//! Buttons, icons and the other small things that a person clicks.

use os_core::{ButtonKind, IconName, Tone, UiNode, tr};
use os_look::canvas::rect;
use os_look::skin::{BLACK, Fill};
use os_look::theme::{Family, State};
use os_look::widgets::Kind;

use super::Painter;
use crate::ui::icons::{app_picture, sign};
use crate::ui::layout::key_caps::keys_on_button;
use crate::ui::layout::preview::preview_parts;
use crate::ui::layout::{Placed, SliderPart, Surface, chart_of, date_words, tone_look};
use crate::ui::rect::Rect;

impl Painter<'_> {
    pub(super) fn button(&mut self, placed: &Placed) {
        let UiNode::Button { id, label, kind, disabled, icon, active, tone, .. } = &*placed.node
        else {
            return;
        };
        if let Some(keys) = keys_on_button(&placed.node) {
            return self.keys_button(placed, label, &keys);
        }
        if *kind == ButtonKind::Quiet && !self.view.is_near(placed.window, id) {
            return;
        }
        let theme = self.ui.theme;
        let rect = placed.rect.into();
        let state = self.state(placed, *disabled, *active);
        let icon = icon.map(sign);
        // What is off says so, and nothing else.
        let tone = tone_look(*tone, theme).filter(|_| !disabled);
        let look = match kind {
            ButtonKind::Normal => Kind::Normal,
            ButtonKind::Primary => Kind::Primary,
            ButtonKind::Ghost => Kind::Ghost,
            ButtonKind::Fix => Kind::Fix,
            ButtonKind::Plain | ButtonKind::Quiet => Kind::Plain,
            ButtonKind::Accent => Kind::Accent,
        };
        let mut radius =
            if look == Kind::Primary { &theme.primary } else { &theme.button }.normal.radius[0];
        match (kind, icon) {
            (ButtonKind::Ghost, _) => return self.suggestion(placed, label, state),
            (ButtonKind::Fix, _) => self.ui.button(rect, label, Some("sparkles"), look, state),
            // Among the keys of a calculator it is a key too.
            (_, Some(icon)) if label.is_empty() && rect.w < theme.tool_size() * 1.3 => {
                radius = theme.tool.normal.radius[0];
                self.ui.tool(rect, icon, state);
            }
            (ButtonKind::Normal | ButtonKind::Primary | ButtonKind::Accent, None)
                if label.chars().count() == 1 =>
            {
                self.ui.key_cap(rect, label, look, state);
            }
            _ => match tone {
                Some(tone) => self.ui.toned_button(rect, label, icon, (look, state), &tone),
                None => self.ui.button(rect, label, icon, look, state),
            },
        }
        if self.is_focused(placed) {
            self.ui.focus(rect, radius);
        }
    }

    /// What the agent would do next. The key `Tab` accepts it.
    fn suggestion(&mut self, placed: &Placed, label: &str, state: State) {
        let theme = self.ui.theme;
        let all = placed.rect;
        self.ui.button(all.into(), "", None, Kind::Ghost, state);
        let (key_w, key_h) = (theme.key_w(tr("key|Tab")), theme.key_h());
        let size = theme.small_icon();
        let icon = rect((all.x + 10) as f32, all.y as f32, size, all.h as f32);
        let left = 16.0 + size;
        self.ui.icon("sparkles", icon, theme.agent);
        let word = rect(
            all.x as f32 + left,
            all.y as f32,
            all.w as f32 - left - key_w - 16.0,
            all.h as f32,
        );
        self.ui.canvas.label_cut(word, label, theme.control, theme.agent, 0.0);
        let y = all.y as f32 + ((all.h as f32 - key_h) / 2.0).round();
        self.ui.key(rect(all.right() as f32 - key_w - 8.0, y, key_w, key_h), tr("key|Tab"));
    }

    pub(super) fn checkbox(&mut self, placed: &Placed, label: &str, checked: bool) {
        let done = matches!(&*placed.node, UiNode::Checkbox { done_style: true, .. });
        self.ui.checkbox(placed.rect.into(), label, checked, done);
        if self.is_focused(placed) {
            self.mark_focus(self.check_of(placed.rect), self.ui.theme.check_box.normal.radius[0]);
        }
    }

    pub(super) fn radio(
        &mut self,
        placed: &Placed,
        boxes: &[Rect],
        options: &[String],
        selected: usize,
    ) {
        for (index, (option, label)) in boxes.iter().zip(options).enumerate() {
            self.ui.radio((*option).into(), label, index == selected);
            if index == selected && self.is_focused(placed) {
                self.mark_focus(self.check_of(*option), self.ui.theme.check / 2.0);
            }
        }
    }

    /// The box of a checkbox or an option, without its label.
    fn check_of(&self, all: Rect) -> os_look::Rect {
        let size = self.ui.theme.check;
        rect(all.x as f32, (all.y as f32 + (all.h as f32 - size) / 2.0).round(), size, size)
    }

    /// Dots go inside of a box, so a small one needs them around it.
    fn mark_focus(&mut self, check: os_look::Rect, radius: f32) {
        let is_dotted = matches!(self.ui.theme.family, Family::Win95 | Family::Xp);
        self.ui.focus(if is_dotted { check.grow(6.0) } else { check }, radius);
    }

    pub(super) fn slider(&mut self, placed: &Placed, part: &SliderPart) {
        self.ui.slider(placed.rect.into(), part.share);
        if self.is_focused(placed) {
            let thumb = part.thumb.inset(1);
            self.ui.focus(thumb.into(), thumb.h as f32 / 2.0);
        }
    }

    pub(super) fn select(&mut self, placed: &Placed, chosen: &str) {
        self.ui.select(placed.rect.into(), chosen, self.is_open(placed));
        if self.is_focused(placed) && !self.is_open(placed) {
            self.ui.focus(placed.rect.into(), self.ui.theme.button.normal.radius[0]);
        }
    }

    pub(super) fn date_field(&mut self, placed: &Placed, value: &str, placeholder: &str) {
        let is_open = self.is_open(placed) || self.is_focused(placed);
        let typed = &self.view.typed_day;
        if self.is_open(placed) && !typed.is_empty() {
            return self.ui.typed_date(placed.rect.into(), typed);
        }
        let words = if value.is_empty() { placeholder.into() } else { date_words(value) };
        self.ui.date_field(placed.rect.into(), &words, value.is_empty(), is_open);
    }

    pub(super) fn progress(&mut self, placed: &Placed, share: f32, tone: Tone) {
        match tone_look(tone, self.ui.theme) {
            Some(look) => self.ui.toned_progress(placed.rect.into(), share, &look),
            None => self.ui.progress(placed.rect.into(), share),
        }
    }

    pub(super) fn chart(&mut self, placed: &Placed) {
        let Some(chart) = chart_of(&placed.node, self.ui.theme) else { return };
        let spot = self.view.chart.filter(|spot| spot.chart == placed.rect);
        self.ui.chart(placed.rect.into(), &chart, spot.map(|spot| spot.index));
    }

    /// A menu of an app, in the row below its title.
    pub(super) fn menu(&mut self, placed: &Placed, label: &str) {
        let theme = self.ui.theme;
        let ground = placed.rect.inset(1).into();
        let mut ink = self.ink(placed);
        if self.is_open(placed) {
            self.ui.canvas.skin(ground, &theme.menu_on);
            ink = theme.menu_on.ink;
        } else if self.is_hovered(placed) {
            self.ui.canvas.skin(ground, &theme.hover);
        }
        self.ui.canvas.label(placed.rect.into(), label, theme.body, ink, 0.5);
    }

    pub(super) fn icon(&mut self, placed: &Placed, name: IconName, label: &str) {
        let picture = app_picture(name);
        if placed.surface == Surface::Desktop || !label.is_empty() {
            let chosen = self.is_focused(placed);
            let in_window = placed.surface != Surface::Desktop;
            return self.ui.desk_icon(placed.rect.into(), picture, label, chosen, in_window);
        }
        let size = placed.rect.w.min(placed.rect.h) as f32;
        let (x, y) = (placed.rect.x as f32, placed.rect.y as f32);
        os_look::icons::picture(self.ui.canvas, self.ui.theme, picture, x, y, size);
    }

    /// A theme, as a small desktop with its name below.
    pub(super) fn preview(&mut self, placed: &Placed, id: &str, label: &str, selected: bool) {
        let theme = self.ui.theme;
        let (picture, name) = preview_parts(placed.rect);
        let radius = theme.window.radius[2].min(8.0);
        let radii = [radius; 4];
        if let Some((.., pixels)) = self.previews.get(&(id.to_string(), picture.w)) {
            self.ui.canvas.clip(picture.into(), radii);
            self.ui.canvas.stamp(picture.into(), pixels, false);
            self.ui.canvas.unclip();
        }
        let around = |by: i32| os_look::Rect::from(picture.inset(-by));
        let outer = if radius > 0.0 { [radius + 3.0; 4] } else { [0.0; 4] };
        if selected {
            self.ui.canvas.ring(around(3), outer, 2.0, &Fill::Solid(theme.accent));
        } else if self.is_hovered(placed) || self.is_focused(placed) {
            self.ui.canvas.ring(around(3), outer, 2.0, &Fill::Solid(theme.accent.alpha(45)));
        }
        self.ui.canvas.ring(around(0), radii, 1.0, &Fill::Solid(BLACK.alpha(25)));
        let font = if selected { theme.strong } else { theme.body };
        self.ui.canvas.label_cut(name.into(), label, font, theme.text, 0.5);
    }
}

/// How much is done, from 0 to 1. Numbers that make no sense count as nothing.
pub fn progress_share(value: f32, max: f32) -> f32 {
    let share = value / max;
    if share.is_finite() { share.clamp(0.0, 1.0) } else { 0.0 }
}
