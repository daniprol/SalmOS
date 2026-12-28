//! The colors of a conversation.

use super::*;

/// The names of people. Each theme makes them as dark or as light as its page needs.
const NAMES: [Rgba; 8] = [
    hex(0x2563eb),
    hex(0x15803d),
    hex(0x7c3aed),
    hex(0xc2410c),
    hex(0xbe185d),
    hex(0x0f766e),
    hex(0xb91c1c),
    hex(0x854d0e),
];
/// The least contrast with the page (the WCAG AA level).
const LEAST: f32 = 4.5;

impl Theme {
    /// The color of a person's name. Any number is right.
    pub fn name_ink(&self, tone: u32) -> Rgba {
        match self.family {
            Family::Contrast => self.accent,
            _ => self.readable(NAMES[tone as usize % NAMES.len()]),
        }
    }

    pub fn warning_ink(&self) -> Rgba {
        self.readable(self.warn)
    }

    /// The same color, or as much closer to the one of texts as it needs.
    pub(super) fn readable(&self, color: Rgba) -> Rgba {
        let paper = self.paper();
        let steps = (0..=10).map(|step| color.mix(self.text, step as f32 / 10.0));
        steps.into_iter().find(|ink| contrast(*ink, paper) >= LEAST).unwrap_or(self.text)
    }
}

impl Ui<'_> {
    /// The ground of a line that is for the person at this computer.
    pub fn called(&mut self, r: Rect) {
        let accent = self.theme.accent;
        self.canvas.rect(r, accent.alpha(10));
        self.canvas.rect(rect(r.x, r.y, 3.0, r.h), accent);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_name_can_be_read_in_every_theme() {
        for theme in all() {
            for tone in 0..NAMES.len() as u32 {
                assert!(contrast(theme.name_ink(tone), theme.paper()) >= LEAST, "{}", theme.id);
            }
            assert!(contrast(theme.warning_ink(), theme.paper()) >= LEAST, "{}", theme.id);
        }
    }
}
