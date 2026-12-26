//! How much room the widgets of a theme need. Layout asks here, and the painters keep to it.

use super::*;
use crate::text::{Font, measure};

/// The height of a dividing line in a menu.
pub const MENU_RULE: f32 = 9.;
/// Between an item of a menu and its keys.
pub(super) const MENU_KEYS_GAP: f32 = 24.;

impl Theme {
    /// Windows from the time before flat design: small letters, arrows on the scrollbars.
    pub fn is_classic(&self) -> bool {
        self.arrows
    }

    /// Themes with thick lines around everything.
    pub fn is_bold(&self) -> bool {
        self.stroke > 2.
    }

    /// The width of the lines between things.
    pub fn line_w(&self) -> f32 {
        if self.is_bold() { 2. } else { 1. }
    }

    /// The label as this theme writes it.
    pub fn caps(&self, label: &str) -> String {
        if self.caps { label.to_uppercase() } else { label.into() }
    }

    /// The height of a line of text.
    pub fn line_of(&self, font: Font) -> f32 {
        if font == self.mono {
            (font.size * 1.5).round()
        } else {
            (font.size * 1.3).round().max(self.line_h)
        }
    }

    pub fn button_w(&self, label: &str, has_icon: bool) -> f32 {
        let icon = if has_icon { self.icon + 6. } else { 0. };
        let w = measure(&self.caps(label), self.control) + self.button_pad * 2. + icon;
        w.max(self.control_size(if self.is_classic() { 75. } else { 64. })).ceil()
    }

    /// A small button inside a line of text.
    pub fn fix_w(&self, label: &str) -> f32 {
        (measure(label, self.control) + 22. + self.icon).ceil()
    }

    pub fn fix_h(&self) -> f32 {
        (self.control_h - 4.).min(self.tall(24.))
    }

    pub fn check_w(&self, label: &str) -> f32 {
        self.check + self.check_gap() + measure(label, self.body).ceil()
    }

    /// Between a checkbox and its label.
    pub fn check_gap(&self) -> f32 {
        if self.family == Family::Win95 { 6. } else { 9. }
    }

    pub fn select_w(&self, option: &str) -> f32 {
        (measure(option, self.body) + self.field_pad * 2. + self.control_size(24.)).ceil()
    }

    /// A button in a toolbar.
    pub fn tool_size(&self) -> f32 {
        self.square(match self.family {
            Family::Win95 | Family::Mac => 24.,
            Family::Xp => 26.,
            Family::Breeze => 30.,
            Family::Material => 36.,
            _ => 32.,
        })
    }

    /// The space at both ends of a toolbar.
    pub fn toolbar_pad(&self) -> f32 {
        match self.family {
            Family::Win95 => 2.,
            Family::Xp => 4.,
            Family::Breeze => 6.,
            _ => 10.,
        }
    }

    /// The line at the bottom of a window that says how things are.
    pub fn status_h(&self) -> f32 {
        self.tall(if self.is_classic() { 22. } else { 28. })
    }

    pub fn progress_h(&self) -> f32 {
        self.control_size(match self.family {
            Family::Mac | Family::Breeze => 7.,
            Family::Shadcn | Family::Upstream => 8.,
            Family::Material => 4.,
            Family::Win95 | Family::Xp => 17.,
            _ => 16.,
        })
    }

    /// The headings of a table.
    pub fn head_h(&self) -> f32 {
        match self.family {
            Family::Win95 | Family::Xp => self.tall(20.),
            Family::Mac => self.tall(23.),
            _ => self.row_h.max(self.tall(28.)),
        }
    }

    pub fn menu_row_h(&self) -> f32 {
        self.tall(match self.family {
            Family::Win95 => 20.,
            Family::Xp => 21.,
            Family::Mac => 22.,
            Family::Material => 36.,
            Family::Breeze => 28.,
            _ => 32.,
        })
    }

    /// The space around the rows of a menu.
    pub fn menu_pad(&self) -> f32 {
        match self.family {
            Family::Win95 => 3.,
            Family::Xp => 2.,
            Family::Material => 8.,
            _ => 5.,
        }
    }

    /// The width that a menu needs for this item.
    pub fn menu_w(&self, item: &MenuRow) -> f32 {
        let icon = if item.has_icons { self.menu_icon_w() } else { 0. };
        let keys = match item.keys {
            "" => 0.,
            keys => measure(keys, self.small) + MENU_KEYS_GAP,
        };
        let around = self.menu_pad() * 2. + self.menu_inset() * 2. + 12.;
        (measure(item.label, self.body) + icon + keys + around).ceil()
    }

    pub(super) fn menu_inset(&self) -> f32 {
        if self.family == Family::Material { 16. } else { 8. }
    }

    pub(super) fn menu_icon_w(&self) -> f32 {
        self.small_icon() + if self.family == Family::Material { 20. } else { 9. }
    }

    pub fn tip_h(&self) -> f32 {
        self.tall(if self.is_classic() { 19. } else { 24. })
    }

    pub fn tip_w(&self, text: &str) -> f32 {
        (measure(text, self.small) + if self.is_classic() { 10. } else { 16. }).ceil()
    }

    /// The label for a key, such as `Enter`.
    pub fn key_w(&self, key: &str) -> f32 {
        (measure(key, self.small) + 10.).ceil()
    }

    pub fn key_h(&self) -> f32 {
        self.tall(if self.is_classic() { 16. } else { 19. })
    }

    /// The room for the thumb of a slider.
    pub fn slider_thumb(&self) -> f32 {
        self.control_size(20.)
    }
}
