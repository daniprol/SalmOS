//! The same theme with larger or smaller letters, icons, buttons and spaces.
//!
//! A person chooses each of them alone, so whatever holds a text or an icon grows with it: a row with
//! large letters is higher, also when the rows themselves have the usual size. The painters and the
//! layout ask [`Theme::tall`] and its neighbours instead of using a number of their own.

use super::Theme;
use crate::text::Font;

/// How large things are, as parts of the size that the theme gives them.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sizes {
    pub text: f32,
    /// The letters of the terminal and of code.
    pub code: f32,
    /// The small ones, in lists, menus and buttons.
    pub icons: f32,
    /// Those on the desktop and in the dock.
    pub desktop_icons: f32,
    /// Buttons, fields, rows, titles and scrollbars.
    pub controls: f32,
    pub spacing: f32,
    pub taskbar: f32,
}

impl Default for Sizes {
    fn default() -> Self {
        Sizes {
            text: 1.,
            code: 1.,
            icons: 1.,
            desktop_icons: 1.,
            controls: 1.,
            spacing: 1.,
            taskbar: 1.,
        }
    }
}

/// The size of an icon in a row or a menu.
const SMALL_ICON: f32 = 16.;
/// The height of a line for letters of size 1.
const LINE: f32 = 1.3;

impl Theme {
    /// The theme with other sizes. Only for one that has the usual ones.
    pub fn sized(&self, sizes: Sizes) -> Theme {
        let mut new = Theme { sizes, ..self.clone() };
        if sizes == Sizes::default() {
            return new;
        }
        for font in [
            &mut new.body,
            &mut new.strong,
            &mut new.small,
            &mut new.heading,
            &mut new.title,
            &mut new.control,
        ] {
            *font = larger(*font, sizes.text);
        }
        new.mono = larger(self.mono, sizes.code);
        new.line_h = (self.line_h * sizes.text).round();
        // From here on `new` knows its letters, so it can say how high things are.
        new.icon = (self.icon * sizes.icons).round();
        new.check = (self.check * sizes.controls).round();
        new.scroll_w = (self.scroll_w * sizes.controls).round();
        new.control_h = new.tall(self.control_h);
        new.row_h = new.tall(self.row_h);
        new.title_h = new.tall(self.title_h);
        let more_control = new.control_h - self.control_h;
        let more_tool = new.tool_size() - self.tool_size();
        new.toolbar_h = self.toolbar_h + more_control.max(more_tool);
        new.bar_h = new.holding((self.bar_h * sizes.taskbar).round(), self.bar_h);
        new.button_pad = (self.button_pad * sizes.controls).round();
        new.field_pad = (self.field_pad * sizes.controls).round();
        new.pad = new.space(self.pad);
        new.gap = new.space(self.gap);
        new
    }

    /// How much higher a line of text is than at the usual size.
    fn more_text(&self) -> f32 {
        let usual = self.body.size / self.sizes.text;
        ((self.body.size - usual) * LINE).round()
    }

    /// Makes room for the letters and the small icon in something that has this height at the usual size.
    fn holding(&self, height: f32, usual: f32) -> f32 {
        let around = (usual - SMALL_ICON).clamp(0., 6.);
        let icon = if self.sizes.icons > 1. { self.small_icon() + around } else { 0. };
        (height + self.more_text()).max(icon)
    }

    /// The height of something with a line of text in it, when it is `usual` at the usual size.
    pub fn tall(&self, usual: f32) -> f32 {
        if self.sizes == Sizes::default() {
            return usual;
        }
        self.holding((usual * self.sizes.controls).round(), usual)
    }

    /// The side of a button with nothing but an icon on it.
    pub fn square(&self, usual: f32) -> f32 {
        let least = if self.sizes.icons > 1. { self.icon + 6. } else { 0. };
        self.control_size(usual).max(least)
    }

    /// A length of a button, a mark or another thing to click, without letters in it.
    pub fn control_size(&self, usual: f32) -> f32 {
        scaled(usual, self.sizes.controls)
    }

    /// A length that only depends on the letters, such as the width of a column.
    pub fn text_size(&self, usual: f32) -> f32 {
        scaled(usual, self.sizes.text)
    }

    /// A distance between things.
    pub fn space(&self, usual: f32) -> f32 {
        scaled(usual, self.sizes.spacing)
    }

    /// A small icon that has this size usually.
    pub fn icon_size(&self, usual: f32) -> f32 {
        scaled(usual, self.sizes.icons)
    }

    /// The width and height of the pictures in rows, tabs and menus.
    pub fn small_icon(&self) -> f32 {
        self.icon_size(SMALL_ICON)
    }
}

/// Whole pixels, but nothing changes at the usual size.
fn scaled(usual: f32, by: f32) -> f32 {
    if by == 1. { usual } else { (usual * by).round() }
}

fn larger(font: Font, by: f32) -> Font {
    Font { size: scaled(font.size * 2., by) / 2., track: font.track * by, ..font }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::all;

    #[test]
    fn the_usual_sizes_change_nothing() {
        for theme in all() {
            assert_eq!(theme.sized(Sizes::default()), theme);
        }
    }

    #[test]
    fn whatever_holds_a_text_or_an_icon_grows_with_it() {
        for theme in all() {
            let large = theme.sized(Sizes { text: 1.5, ..Sizes::default() });
            let more = large.line_of(large.body) - theme.line_of(theme.body);
            assert!(more >= 5., "{}", theme.id);
            for (name, height) in [
                ("control", |theme: &Theme| theme.control_h),
                ("row", |theme| theme.row_h),
                ("title", |theme| theme.title_h),
                ("bar", |theme| theme.bar_h),
                ("menu", Theme::menu_row_h),
                ("tip", Theme::tip_h),
            ] as [(&str, fn(&Theme) -> f32); 6]
            {
                assert!(height(&large) >= height(&theme) + 5., "{} {name}", theme.id);
            }
            let icons = theme.sized(Sizes { icons: 1.5, ..Sizes::default() });
            for height in [icons.row_h, icons.menu_row_h(), icons.bar_h, icons.tool_size()] {
                assert!(height >= icons.small_icon() + 2., "{} {height}", theme.id);
            }
        }
    }

    #[test]
    fn each_size_can_change_alone() {
        let theme = &all()[0];
        let roomy = theme.sized(Sizes { spacing: 1.5, ..Sizes::default() });
        assert_eq!((roomy.pad, roomy.gap), (theme.pad * 1.5, theme.gap * 1.5));
        assert_eq!((roomy.body, roomy.row_h, roomy.bar_h), (theme.body, theme.row_h, theme.bar_h));
        let code = theme.sized(Sizes { code: 1.5, ..Sizes::default() });
        assert!(code.mono.size > theme.mono.size && code.body == theme.body);
    }
}
