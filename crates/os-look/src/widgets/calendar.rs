//! The field for a date, and the calendar that opens below it.

use super::*;
use crate::text::measure;

/// Around the calendar, inside of its frame.
const PAD: f32 = 8.;

/// What is special about a day.
#[derive(Debug, Clone, Copy, Default)]
pub struct DayLook {
    /// It is the one in the field.
    pub is_chosen: bool,
    /// The mouse or the keyboard is on it.
    pub on: bool,
    pub is_today: bool,
    /// It belongs to the month before or after.
    pub is_beside: bool,
    /// It can't be chosen.
    pub off: bool,
}

impl Theme {
    /// The width of a field in which this fits, such as a day in September.
    pub fn date_w(&self, longest: &str) -> f32 {
        (measure(longest, self.body) + self.field_pad * 2. + self.small_icon() + 12.).ceil()
    }

    /// The side of the square for a day. The name of the longest month needs three of them.
    pub fn day_size(&self, months: &[String]) -> f32 {
        let widest = months.iter().map(|month| measure(month, self.strong)).fold(0., f32::max);
        self.square(if self.is_classic() { 24. } else { 32. }).max((widest / 3.).ceil() + 1.)
    }

    pub fn calendar_pad(&self) -> f32 {
        PAD
    }
}

impl Ui<'_> {
    /// `is_hint`: nothing is chosen, and the words say what is missing.
    pub fn date_field(&mut self, r: Rect, words: &str, is_hint: bool, open: bool) {
        let t = self.theme;
        let room = self.empty_date_field(r, open);
        let ink = if is_hint { t.dim } else { t.text };
        self.canvas.label_cut(room, words, t.body, ink, 0.);
    }

    /// What the person types, with the caret behind it. Of long words the end shows.
    pub fn typed_date(&mut self, r: Rect, words: &str) {
        let t = self.theme;
        let room = self.empty_date_field(r, true);
        let mut end = words;
        while self.canvas.measure(end, t.body) > room.w - 2. {
            let mut letters = end.chars();
            if letters.next().is_none() {
                break;
            }
            end = letters.as_str();
        }
        let words_end = self.canvas.label(room, end, t.body, t.text, 0.);
        let line_h = t.body.size * 1.3;
        self.caret(rect(words_end + 1., r.y + (r.h - line_h) / 2., 1., line_h));
    }

    /// The box and its picture. Gives the room for the words.
    fn empty_date_field(&mut self, r: Rect, open: bool) -> Rect {
        let t = self.theme;
        self.field(r, open);
        let size = t.small_icon();
        let x = r.right() - t.field_pad - size;
        self.icon("calendar-days", rect(x, r.y, size, r.h), t.dim);
        rect(r.x + t.field_pad, r.y, (x - r.x - t.field_pad - 4.).max(0.), r.h)
    }

    /// The month, or the name of a day of the week above its column.
    pub fn calendar_words(&mut self, r: Rect, words: &str, is_month: bool) {
        let t = self.theme;
        let (font, ink) = if is_month { (t.strong, t.menu.ink) } else { (t.small, t.dim) };
        self.canvas.label_cut(r, words, font, ink, 0.5);
    }

    pub fn calendar_day(&mut self, r: Rect, words: &str, look: DayLook) {
        let t = self.theme;
        let box_ = r.inset(1.);
        let round = if t.is_classic() { 0. } else { t.menu_on.radius[0].min(box_.h / 2.) };
        let mut ink = if look.off {
            t.menu_off()
        } else if look.is_beside {
            t.dim
        } else {
            t.menu.ink
        };
        if look.is_chosen {
            let chosen = t.primary.normal.clone().flat().round(round);
            self.canvas.skin(box_, &chosen);
            ink = chosen.ink;
        } else if look.on && !look.off {
            self.canvas.skin(box_, &t.menu_on.clone().round(round));
            ink = t.menu_on.ink;
        }
        if look.is_today && !look.is_chosen {
            self.canvas.ring(box_, [round; 4], t.line_w(), &Fill::Solid(t.accent));
        } else if look.on && look.is_chosen {
            self.canvas.ring(r.grow(1.), [round + 1.; 4], t.line_w(), &Fill::Solid(t.accent));
        }
        self.canvas.label(r, words, t.body, ink, 0.5);
    }
}
