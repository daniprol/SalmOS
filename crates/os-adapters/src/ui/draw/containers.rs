//! The grounds of widgets that hold others. Their children are drawn afterwards, on top.

use os_look::Theme;
use os_look::canvas::rect;
use os_look::skin::Skin;

use super::Painter;
use crate::ui::font::Font;
use crate::ui::layout::{Parts, Placed, ScrollArea, SplitPart, Surface, TabsPart};
use crate::ui::rect::Rect;

/// The space beside the text at the bottom of a window, and its font.
pub fn status_letters(theme: &Theme) -> (i32, Font) {
    if theme.is_classic() { (8, theme.body) } else { (12, theme.small) }
}

impl Painter<'_> {
    pub(super) fn split_pane(&mut self, placed: &Placed, part: &SplitPart) {
        match part.side {
            Some(side) => self.ui.side(side.into()),
            None => {
                self.ui.stand(part.line.x as f32, placed.rect.y as f32, placed.rect.h as f32);
            }
        }
    }

    /// The line between two sides that the mouse can take now, or has taken. It is on top of both.
    pub(super) fn moving_line(&mut self, boxes: &[Placed]) {
        let Some(key) = &self.view.hovered_line else { return };
        for placed in boxes {
            let Parts::Split(part) = &placed.parts else { continue };
            if key.is(placed.window, &part.name) {
                let line = part.line;
                let grip = Rect::new(line.x - 1, line.y, 3, line.h).intersect(placed.clip);
                self.ui.canvas.rect(grip.into(), self.ui.theme.accent);
            }
        }
    }

    pub(super) fn tabs(&mut self, placed: &Placed, part: &TabsPart, labels: &[String], on: usize) {
        let boxes: Vec<_> = part.tabs.iter().map(|tab| (*tab).into()).collect();
        let pointed = self.view.hovered_cross.filter(|_| self.is_hovered(placed));
        let crosses = (!part.crosses.is_empty()).then_some(pointed);
        self.ui.tabs(placed.rect.into(), &boxes, labels, on, crosses);
        if self.is_focused(placed)
            && let Some(tab) = boxes.get(on)
        {
            self.ui.focus(*tab, self.ui.theme.tab.normal.radius[0]);
        }
    }

    pub(super) fn scroll(&mut self, placed: &Placed, area: &ScrollArea) {
        if placed.surface == Surface::Face {
            self.ui.canvas.skin(placed.rect.into(), &self.ui.theme.list);
        }
        if area.max > 0 {
            self.scrollbar(area);
        }
    }

    /// The line at the bottom of a window.
    pub(super) fn status(&mut self, placed: &Placed, content: &str) {
        let theme = self.ui.theme;
        self.ui.status(placed.rect.into());
        let Rect { x, y, w, h } = placed.rect;
        let (margin, font) = status_letters(theme);
        let ink = if theme.is_classic() { theme.text } else { theme.dim };
        let room = rect((x + margin) as f32, y as f32, (w - margin * 2) as f32, h as f32);
        self.ui.canvas.label_cut(room, content, font, ink, 0.0);
    }

    /// Missing pixels stay empty and extra ones are ignored.
    pub(super) fn bitmap(&mut self, frame: Rect, width: u32, pixels: &[u32]) {
        let line = Skin { shadows: Vec::new(), radius: [0.0; 4], ..self.ui.theme.list.clone() };
        self.ui.canvas.skin(frame.into(), &line);
        let inside = frame.inset(1);
        let (w, h) = (width.min(inside.w as u32), inside.h as u32);
        if w == 0 || h == 0 {
            return;
        }
        let mut rgba = vec![0; (w * h * 4) as usize];
        for (row, target) in
            pixels.chunks(width as usize).zip(rgba.chunks_exact_mut(w as usize * 4))
        {
            for (pixel, bytes) in row.iter().zip(target.as_chunks_mut::<4>().0) {
                let [_, red, green, blue] = pixel.to_be_bytes();
                bytes.copy_from_slice(&[red, green, blue, 255]);
            }
        }
        self.ui.canvas.picture(inside.into(), w as u16, h as u16, &rgba, false);
    }
}
