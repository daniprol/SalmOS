//! The 16x16 icons and the 7x7 marks, as rows of characters from `assets/icons.json`.

use std::collections::HashMap;
use std::sync::OnceLock;

use os_core::IconName;
use os_core::theme::Glyph;
use serde::Deserialize;

pub const ICON_SIZE: i32 = 16;
pub const MARK_SIZE: i32 = 7;

/// `#` is ink, `o` paper, `+` fill and `.` see-through. Marks only have ink.
pub type Picture = Vec<String>;

#[derive(Deserialize)]
struct Pictures {
    icons: HashMap<String, Picture>,
    marks: HashMap<String, Picture>,
}

fn pictures() -> &'static Pictures {
    static PICTURES: OnceLock<Pictures> = OnceLock::new();
    PICTURES.get_or_init(|| {
        serde_json::from_str(include_str!("assets/icons.json")).expect("icons.json is built in")
    })
}

pub fn icon(name: IconName) -> &'static Picture {
    &pictures().icons[icon_name(name)]
}

pub fn mark(glyph: Glyph) -> &'static Picture {
    &pictures().marks[mark_name(glyph)]
}

/// The little star that marks the agent.
pub fn spark() -> &'static Picture {
    &pictures().marks["Spark"]
}

pub fn icon_name(name: IconName) -> &'static str {
    match name {
        IconName::Folder => "folder",
        IconName::File => "file",
        IconName::Notes => "notes",
        IconName::Terminal => "terminal",
        IconName::Globe => "globe",
        IconName::Gear => "gear",
        IconName::Trash => "trash",
        IconName::Computer => "computer",
        IconName::Agent => "agent",
        IconName::Info => "info",
        IconName::Warning => "warning",
        IconName::Question => "question",
    }
}

fn mark_name(glyph: Glyph) -> &'static str {
    match glyph {
        Glyph::Blank => "Blank",
        Glyph::Cross => "Cross",
        Glyph::Tick => "Tick",
        Glyph::Dash => "Dash",
        Glyph::Low => "Low",
        Glyph::Square => "Square",
        Glyph::Nested => "Nested",
        Glyph::Shade => "Shade",
        Glyph::Dot => "Dot",
        Glyph::Up => "Up",
        Glyph::Down => "Down",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_icon_and_mark_exists_at_its_size() {
        use Glyph::*;
        use IconName::*;
        for name in [
            Folder, File, Notes, Terminal, Globe, Gear, Trash, Computer, Agent, Info, Warning,
            Question,
        ] {
            assert_is_square(icon(name), ICON_SIZE);
        }
        for glyph in [Cross, Tick, Dash, Low, Square, Nested, Shade, Dot, Up, Down] {
            assert_is_square(mark(glyph), MARK_SIZE);
        }
        assert_is_square(spark(), MARK_SIZE);
        assert!(mark(Blank).is_empty());
    }

    fn assert_is_square(picture: &Picture, size: i32) {
        assert_eq!(picture.len(), size as usize);
        assert!(picture.iter().all(|row| row.len() == size as usize));
    }
}
