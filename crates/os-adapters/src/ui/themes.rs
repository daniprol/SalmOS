//! The collection of themes: the built-in ones, and those that people add as JSON files.

use std::path::Path;

use os_core::Theme;
use os_core::theme::{Color, Colors, Look, WallpaperKind};

use super::canvas::color::{mix, percent};

/// Text needs at least this much contrast with its background (the WCAG AA level).
pub const MIN_CONTRAST: f64 = 4.5;
/// The label of a disabled button may be faint, but not invisible.
const MIN_FADED_CONTRAST: f64 = 2.0;

#[derive(Debug, Clone, PartialEq)]
pub struct Themes(Vec<Theme>);

impl Default for Themes {
    fn default() -> Self {
        Themes::built_in()
    }
}

impl Themes {
    pub fn built_in() -> Self {
        let json = include_str!("assets/themes.json");
        Themes(serde_json::from_str(json).expect("themes.json is built in"))
    }

    /// Adds every `*.json` file of a folder, one theme per file. A theme with the id of an
    /// earlier one replaces it. Returns one line per problem: a broken file never stops the OS.
    pub fn add_folder(&mut self, folder: &Path) -> Vec<String> {
        let Ok(entries) = std::fs::read_dir(folder) else { return Vec::new() };
        let mut paths: Vec<_> = entries.flatten().map(|entry| entry.path()).collect();
        paths.retain(|path| path.extension().is_some_and(|extension| extension == "json"));
        paths.sort();

        let mut problems = Vec::new();
        for path in paths {
            match read_theme(&path) {
                Ok(theme) => {
                    for pair in low_contrast(&theme) {
                        problems.push(format!("{}: hard to read: {pair}", path.display()));
                    }
                    self.add(theme);
                }
                Err(error) => problems.push(format!("{}: {error}", path.display())),
            }
        }
        problems
    }

    fn add(&mut self, theme: Theme) {
        match self.0.iter_mut().find(|known| known.id == theme.id) {
            Some(known) => *known = theme,
            None => self.0.push(theme),
        }
    }

    pub fn all(&self) -> &[Theme] {
        &self.0
    }

    /// The theme with this id, or the first one when there is no such theme.
    pub fn find(&self, id: &str) -> &Theme {
        self.0.iter().find(|theme| theme.id == id).unwrap_or(&self.0[0])
    }
}

/// True for the modern themes: antialiased corners and outline fonts.
pub fn is_smooth(theme: &Theme) -> bool {
    theme.look == Look::Smooth
}

/// The label of a disabled button in a Pixel theme: half as strong as an enabled one. Not `dim`,
/// which is for text on the window and can be the color of the button itself.
pub fn faded_label(colors: &Colors) -> Color {
    Color(mix(colors.button.0, colors.button_text.0, 128))
}

fn read_theme(path: &Path) -> Result<Theme, String> {
    let json = std::fs::read_to_string(path).map_err(|error| error.to_string())?;
    serde_json::from_str(&json).map_err(|error| error.to_string())
}

/// The text and background pairs that are too similar to read. On glass and on the wallpaper,
/// text has to be readable over each of the wallpaper's colors.
pub fn low_contrast(theme: &Theme) -> Vec<String> {
    let colors = &theme.colors;
    let mut pairs = vec![
        ("desktop_text on desktop", colors.desktop_text, colors.desktop),
        ("text on face", colors.text, colors.face),
        ("dim on face", colors.dim, colors.face),
        ("field_text on field", colors.field_text, colors.field),
        ("button_text on button", colors.button_text, colors.button),
        ("menu_text on menu", colors.menu_text, colors.menu),
        ("select_text on select", colors.select_text, colors.select),
        ("title_text on title", colors.title_text, colors.title),
        ("title_off_text on title_off", colors.title_off_text, colors.title_off),
        ("agent_text on agent", colors.agent_text, colors.agent),
        ("warn_text on warn", colors.warn_text, colors.warn),
    ];
    for wall in &theme.wallpaper.colors {
        // On a checkerboard, labels have a solid ground of their own.
        if theme.wallpaper.kind != WallpaperKind::Dither {
            pairs.push(("desktop_text on the wallpaper", colors.desktop_text, *wall));
        }
        if theme.glass < 100 {
            let through = |color: Color| Color(mix(wall.0, color.0, percent(theme.glass)));
            pairs.extend([
                ("text on glass", colors.text, through(colors.face)),
                ("dim on glass", colors.dim, through(colors.face)),
                ("menu_text on glass", colors.menu_text, through(colors.menu)),
                ("title_off_text on glass", colors.title_off_text, through(colors.title_off)),
            ]);
        }
    }
    let mut checks: Vec<_> = pairs
        .into_iter()
        .map(|(name, text, ground)| (name, contrast(text, ground), MIN_CONTRAST))
        .collect();
    if !is_smooth(theme) {
        let faded = contrast(faded_label(colors), colors.button);
        checks.push(("button_text of a disabled button", faded, MIN_FADED_CONTRAST));
    }
    checks
        .into_iter()
        .filter(|(_, contrast, needed)| contrast < needed)
        .map(|(name, contrast, needed)| {
            format!("{name} has contrast {contrast:.1}, needs {needed}")
        })
        .collect()
}

pub fn contrast(a: Color, b: Color) -> f64 {
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

fn luminance(color: Color) -> f64 {
    let channel = |shift: u32| {
        let value = f64::from((color.0 >> shift) & 0xff) / 255.0;
        if value <= 0.03928 { value / 12.92 } else { ((value + 0.055) / 1.055).powf(2.4) }
    };
    0.2126 * channel(16) + 0.7152 * channel(8) + 0.0722 * channel(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_built_in_theme_is_readable() {
        let themes = Themes::built_in();
        assert_eq!(themes.all().len(), 17);
        for theme in themes.all() {
            assert_eq!(low_contrast(theme), Vec::<String>::new(), "{}", theme.id);
        }
    }

    #[test]
    fn disabled_buttons_are_readable_when_dim_is_the_color_of_the_button() {
        let mut dos = Themes::built_in().find("dos").clone();
        assert_eq!(dos.colors.dim, dos.colors.button);
        assert!(contrast(faded_label(&dos.colors), dos.colors.button) > MIN_FADED_CONTRAST);
        dos.colors.button_text = Color(0x888888);
        let problems = low_contrast(&dos).join("\n");
        assert!(problems.contains("disabled button has contrast 1.2, needs 2"), "{problems}");
    }

    #[test]
    fn contrast_goes_from_1_to_21() {
        assert_eq!(contrast(Color(0x777777), Color(0x777777)), 1.0);
        assert!((contrast(Color(0), Color(0xffffff)) - 21.0).abs() < 1e-9);
    }

    #[test]
    fn unknown_themes_fall_back_to_the_first() {
        let themes = Themes::built_in();
        assert_eq!(themes.find("beos").name, "BeOS");
        assert_eq!(themes.find("no such theme"), &themes.all()[0]);
    }

    #[test]
    fn a_folder_adds_and_replaces_themes_and_reports_broken_files() {
        let folder = tempfile::tempdir().unwrap();
        let mut mine = Themes::built_in().find("win95").clone();
        mine.name = "My 95".into();
        let mut json = serde_json::to_value(&mine).unwrap();
        json["a field of another version"] = 1.into();
        std::fs::write(folder.path().join("a.json"), json.to_string()).unwrap();
        mine.id = "faint".into();
        mine.colors.text = mine.colors.face;
        std::fs::write(folder.path().join("b.json"), serde_json::to_string(&mine).unwrap())
            .unwrap();
        std::fs::write(folder.path().join("c.json"), "{").unwrap();

        let mut themes = Themes::built_in();
        let problems = themes.add_folder(folder.path());
        assert_eq!(themes.all().len(), 18);
        assert_eq!(themes.find("win95").name, "My 95");
        assert_eq!(problems.len(), 2);
        assert!(problems[0].contains("text on face"));
    }
}
