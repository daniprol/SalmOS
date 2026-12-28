//! What an app tells the person, in the corner of the screen.

use os_look::icons;

use super::Painter;
use crate::ui::icons::app_picture;
use crate::ui::layout::{NoticePart, Placed};

impl Painter<'_> {
    pub(super) fn notice(&mut self, placed: &Placed, part: &NoticePart) {
        let theme = self.ui.theme;
        self.ui.menu(placed.rect.into());
        let icon = part.picture;
        let name = app_picture(part.icon);
        icons::picture(self.ui.canvas, theme, name, icon.x as f32, icon.y as f32, icon.w as f32);
        let ink = theme.menu.ink;
        let quiet = ink.alpha(75);
        let text = part.text.iter().map(|line| (line, theme.body, ink));
        let first = [(&part.app, theme.small, quiet), (&part.title, theme.strong, ink)];
        for ((rect, words), font, ink) in first.into_iter().chain(text) {
            self.ui.canvas.label_cut((*rect).into(), words, font, ink, 0.0);
        }
    }
}
