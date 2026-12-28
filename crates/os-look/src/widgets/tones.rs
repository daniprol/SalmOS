//! What is good, what needs a look soon, and what is wrong: labels, texts, buttons and bars in the colors
//! that a theme has for it.

use super::*;
use crate::text::{Font, measure};
use crate::theme::readable::{contrast, grounds, readable_on};

/// Beside the words of a label.
const LABEL_PAD: f32 = 7.;

impl Theme {
    pub fn label_font(&self) -> Font {
        Font { size: self.small.size, ..self.control }
    }

    pub fn label_h(&self) -> f32 {
        self.line_of(self.label_font()).max(self.small.size + 6.)
    }

    pub fn label_w(&self, words: &str) -> f32 {
        (measure(words, self.label_font()) + LABEL_PAD * 2.).ceil()
    }

    /// The color for words, as dark or as light as windows and pages need.
    pub fn tone_ink(&self, look: &ToneLook) -> Rgba {
        let behind = [grounds(&self.window.fill), vec![self.paper()]].concat();
        readable_on(look.color, self.text, &behind)
    }

    /// For a label that only says what something is. It has a line in the themes whose other labels have one.
    fn quiet_label(&self) -> ToneLook {
        let ground = self.paper().mix(self.text, 0.08);
        let line = if self.tones.good.line == CLEAR { CLEAR } else { self.line };
        ToneLook { color: self.text, ground, ink: self.text, line }
    }

    /// The same theme for something with this tone: its buttons and bars have the color.
    fn toned(&self, look: &ToneLook) -> Theme {
        let mut new = self.clone();
        let ink = self.tone_ink(look);
        let color = look.color;
        let on_color = if contrast(color, WHITE) >= contrast(color, BLACK) { WHITE } else { BLACK };
        let (hover, down) = pressed(color, on_color);
        let main = &mut new.primary;
        main.normal = colored(&main.normal, color, on_color);
        main.hover = main.hover.as_ref().map(|skin| colored(skin, hover, on_color));
        main.down = main.down.as_ref().map(|skin| colored(skin, down, on_color));
        let states = &mut new.button;
        for skin in [Some(&mut states.normal), states.hover.as_mut(), states.down.as_mut()] {
            let Some(skin) = skin else { continue };
            let own = grounds(&skin.fill);
            let behind = if own.is_empty() { grounds(&self.window.fill) } else { own };
            skin.ink = readable_on(look.color, skin.ink, &behind);
        }
        (new.link, new.accent) = (ink, color);
        new.second = None;
        new.bar_fill = colored(&new.bar_fill, color, on_color);
        new
    }
}

/// The color while the mouse is on it, and while it is pressed.
fn pressed(color: Rgba, ink: Rgba) -> (Rgba, Rgba) {
    // Away from the color of the words, so that they stay readable.
    let away = if ink == WHITE { BLACK } else { WHITE };
    (color.mix(away, 0.12), color.mix(away, 0.24))
}

fn colored(skin: &Skin, color: Rgba, ink: Rgba) -> Skin {
    let mut new = Skin { fill: color.into(), ink, ..skin.clone() };
    // Thick black lines belong to their theme. A thin one around a color is a darker one.
    if new.border.0 > 0. && new.border.0 < 2. {
        new.border.1 = color.mix(BLACK, 0.2).into();
    }
    new
}

impl Ui<'_> {
    /// A word in a small box. Without a tone it is a quiet one.
    pub fn tone_label(&mut self, r: Rect, words: &str, look: Option<&ToneLook>) {
        let t = self.theme;
        let round = if t.is_classic() { 0. } else { t.chip.radius[0].min(r.h / 2.) };
        let quiet = t.quiet_label();
        let look = look.unwrap_or(&quiet);
        let line = if look.line == CLEAR { 0. } else { t.line_w().min(1.5) };
        let skin = crate::skin::skin(look.ground, look.ink).round(round).line(line, look.line);
        self.canvas.skin(r, &skin);
        let room = rect(r.x + 3., r.y, (r.w - 6.).max(0.), r.h);
        self.canvas.label_cut(room, words, t.label_font(), skin.ink, 0.5);
    }

    pub fn toned_button(
        &mut self,
        r: Rect,
        label: &str,
        icon: Option<&str>,
        (kind, state): (Kind, State),
        look: &ToneLook,
    ) {
        let theme = self.theme.toned(look);
        Ui { canvas: &mut *self.canvas, theme: &theme, front: self.front }
            .button(r, label, icon, kind, state);
    }

    pub fn toned_progress(&mut self, r: Rect, at: f32, look: &ToneLook) {
        let theme = self.theme.toned(look);
        Ui { canvas: &mut *self.canvas, theme: &theme, front: self.front }.progress(r, at);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::readable::{LEAST, hard_to_read};

    #[test]
    fn every_tone_can_be_read_in_every_theme() {
        for theme in all() {
            let Tones { good, warning, bad } = theme.tones;
            for look in [good, warning, bad] {
                let toned = theme.toned(&look);
                assert!(contrast(theme.tone_ink(&look), theme.paper()) >= LEAST, "{}", theme.id);
                assert!(contrast(toned.primary.normal.ink, look.color) >= LEAST, "{}", theme.id);
                assert_eq!(hard_to_read(&toned), Vec::<String>::new(), "{}", theme.id);
            }
            // Nobody should have to guess which is which.
            assert!(good.color != warning.color && warning.color != bad.color, "{}", theme.id);
        }
    }
}
