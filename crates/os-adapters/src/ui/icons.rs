//! The 16x16 icons, the 9x9 toolbar pictures and the 7x7 marks from `assets/icons.json`, as pixels
//! and as lines.

use std::collections::HashMap;
use std::sync::OnceLock;

use os_core::IconName;
use os_core::theme::Glyph;
use serde::Deserialize;

pub const ICON_SIZE: i32 = 16;
pub const TOOL_SIZE: i32 = 9;
pub const MARK_SIZE: i32 = 7;

/// A point on the grid of a picture. Lines go through several.
type Line = Vec<(f32, f32)>;

/// One icon or mark, drawn for both looks.
pub struct Picture {
    /// Pixel themes: `#` is ink, `o` paper, `+` fill and `.` see-through. Marks only have ink.
    pub pixels: Vec<String>,
    /// Smooth themes.
    pub lines: Vec<Line>,
}

struct Pictures {
    icons: HashMap<String, Picture>,
    tools: HashMap<String, Picture>,
    marks: HashMap<String, Picture>,
    symbols: HashMap<char, Vec<Line>>,
}

fn pictures() -> &'static Pictures {
    #[derive(Deserialize)]
    struct IconFile {
        icons: HashMap<String, Vec<String>>,
        tools: HashMap<String, Vec<String>>,
        marks: HashMap<String, Vec<String>>,
        smooth: Lines,
    }
    #[derive(Deserialize)]
    struct Lines {
        icons: HashMap<String, Vec<Line>>,
        tools: HashMap<String, Vec<Line>>,
        marks: HashMap<String, Vec<Line>>,
        symbols: HashMap<char, Vec<Line>>,
    }
    let both = |pixels: HashMap<String, Vec<String>>, mut lines: HashMap<String, Vec<Line>>| {
        let pictures = pixels.into_iter().map(|(name, pixels)| {
            let lines = lines.remove(&name).unwrap_or_default();
            (name, Picture { pixels, lines })
        });
        pictures.collect()
    };
    static PICTURES: OnceLock<Pictures> = OnceLock::new();
    PICTURES.get_or_init(|| {
        let file: IconFile = serde_json::from_str(include_str!("assets/icons.json"))
            .expect("icons.json is built in");
        Pictures {
            icons: both(file.icons, file.smooth.icons),
            tools: both(file.tools, file.smooth.tools),
            marks: both(file.marks, file.smooth.marks),
            symbols: file.smooth.symbols,
        }
    })
}

/// `None` for what only exists as a toolbar picture, such as `Plus`.
pub fn icon(name: IconName) -> Option<&'static Picture> {
    pictures().icons.get(icon_name(name))
}

/// The picture for toolbars and rows: small, and in one color. Apps without one look like a file.
pub fn tool(name: IconName) -> &'static Picture {
    let name = match name {
        IconName::Folder => "dir",
        name => icon_name(name),
    };
    let tools = &pictures().tools;
    tools.get(name).unwrap_or(&tools["doc"])
}

pub fn mark(glyph: Glyph) -> &'static Picture {
    &pictures().marks[mark_name(glyph)]
}

/// The little star that marks the agent.
pub fn spark() -> &'static Picture {
    &pictures().marks["Spark"]
}

/// Symbols that the outline fonts lack, drawn on the same grid as the marks.
pub fn symbol_lines(ch: char) -> Option<&'static [Line]> {
    match ch {
        '✓' => Some(&mark(Glyph::Tick).lines),
        '✗' => Some(&mark(Glyph::Cross).lines),
        _ => pictures().symbols.get(&ch).map(Vec::as_slice),
    }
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
        IconName::Calculator => "calculator",
        IconName::Todo => "todo",
        IconName::Clock => "clock",
        IconName::Plus => "plus",
        IconName::Up => "up",
        IconName::Undo => "undo",
        IconName::Redo => "redo",
        IconName::Target => "target",
        IconName::Stop => "stop",
        IconName::Close => "close",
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
            Question, Calculator, Todo, Clock,
        ] {
            assert_is_square(icon(name).expect("an icon"), ICON_SIZE);
        }
        for name in [Folder, File, Trash, Plus, IconName::Up, Undo, Redo, Target, Stop, Close] {
            assert_is_square(tool(name), TOOL_SIZE);
        }
        for glyph in [Cross, Tick, Dash, Low, Square, Nested, Shade, Dot, Glyph::Up, Down] {
            assert_is_square(mark(glyph), MARK_SIZE);
        }
        assert_is_square(spark(), MARK_SIZE);
        assert!(mark(Blank).pixels.is_empty());
    }

    fn assert_is_square(picture: &Picture, size: i32) {
        assert_eq!(picture.pixels.len(), size as usize);
        assert!(picture.pixels.iter().all(|row| row.len() == size as usize));
        assert!(!picture.lines.is_empty());
        let mut points = picture.lines.iter().flatten();
        assert!(
            points.all(|(x, y)| (0.0..=size as f32).contains(x) && (0.0..=size as f32).contains(y))
        );
    }
}
