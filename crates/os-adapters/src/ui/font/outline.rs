//! The outline faces of the Smooth themes: Inter and JetBrains Mono, in `assets/fonts`.
//!
//! Widths come from a table in `assets/fonts.json`, so layout never needs the rasteriser and is
//! the same on every machine. The shapes of the letters come from `fontdue`.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::OnceLock;

use fontdue::{Font, FontSettings};
use serde::Deserialize;

use super::{Face, is_invisible};

/// Letters start at one of this many places within a screen pixel, so that they are evenly
/// spaced. They are also drawn this many times larger and then averaged.
const STEPS: i32 = 4;
/// Enough for all letters of a few sizes. The cache starts again when it is full.
const MAX_CACHED: usize = 4000;
/// The width of characters that the table lacks.
const UNKNOWN: u16 = 600;

/// Widths of symbols outside the table, for `Sans`, `SansBold` and `SansMono`.
const EXTRAS: [(char, [u16; 3]); 17] = [
    ('–', [500, 500, 600]),
    ('—', [1000, 1000, 600]),
    ('‘', [261, 294, 600]),
    ('’', [261, 294, 600]),
    ('“', [440, 507, 600]),
    ('”', [440, 501, 600]),
    ('•', [563, 503, 600]),
    ('…', [864, 956, 600]),
    ('€', [667, 679, 600]),
    ('™', [611, 630, 600]),
    ('−', [662, 673, 600]),
    ('↑', [834, 881, 600]),
    ('↓', [834, 881, 600]),
    ('→', [900, 900, 600]),
    ('←', [900, 900, 600]),
    ('✓', [800, 800, 600]),
    ('✗', [800, 800, 600]),
];

/// `outline` in `fonts.json`.
#[derive(Deserialize)]
struct Table {
    /// The letter size, in logical pixels.
    size: f32,
    /// In thousandths of the size, from the space character on.
    advance_per_mille: Advances,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Advances {
    sans: Vec<u16>,
    sans_bold: Vec<u16>,
    sans_mono: Vec<u16>,
}

fn table() -> &'static Table {
    #[derive(Deserialize)]
    struct FontFile {
        sans: Table,
    }
    static TABLE: OnceLock<Table> = OnceLock::new();
    TABLE.get_or_init(|| {
        let file: FontFile = serde_json::from_str(include_str!("../assets/fonts.json"))
            .expect("fonts.json is built in");
        file.sans
    })
}

/// The letter size, in logical pixels.
pub fn size() -> f32 {
    table().size
}

/// 0 for regular, 1 for bold and 2 for monospaced.
fn weight(face: Face) -> usize {
    match face {
        Face::SansBold => 1,
        Face::SansMono => 2,
        _ => 0,
    }
}

/// How far the next letter is, in logical pixels.
pub fn advance(face: Face, ch: char) -> f32 {
    let advances = &table().advance_per_mille;
    let widths = [&advances.sans, &advances.sans_bold, &advances.sans_mono][weight(face)];
    let per_mille = match ch {
        '\t' => widths[0] * 4,
        _ if is_invisible(ch) => 0,
        _ => {
            let ch = lookalike(ch);
            let in_table = (ch as usize).checked_sub(0x20).and_then(|index| widths.get(index));
            let extra = || EXTRAS.iter().find(|(symbol, _)| *symbol == ch);
            let extra = || extra().map(|(_, widths)| widths[weight(face)]);
            in_table.copied().or_else(extra).unwrap_or(UNKNOWN)
        }
    };
    f32::from(per_mille) * table().size / 1000.0
}

fn lookalike(ch: char) -> char {
    match ch {
        '\n' => ' ',
        '‐' | '‑' => '-',
        '‒' | '―' | '─' => '–',
        '│' => '|',
        other => other,
    }
}

/// How much of each screen pixel one letter covers.
pub struct Mask {
    /// The first column, counted from the pixel that the pen is in.
    pub left: i32,
    /// The first row, counted from the baseline. Negative above it.
    pub top: i32,
    pub width: usize,
    /// From 0 to 255, row by row.
    pub coverage: Vec<u8>,
}

/// Calls `draw` with the shape of a letter that is `size` screen pixels large and starts at
/// `pen_x`.
pub fn with_mask(face: Face, ch: char, size: f32, pen_x: f32, draw: impl FnOnce(&Mask)) {
    type Key = (Face, char, u32, i32);
    thread_local! {
        static MASKS: RefCell<HashMap<Key, Mask>> = RefCell::new(HashMap::new());
    }
    let step = ((pen_x - pen_x.floor()) * STEPS as f32) as i32;
    MASKS.with_borrow_mut(|masks| {
        if masks.len() >= MAX_CACHED {
            masks.clear();
        }
        let key = (face, ch, size.to_bits(), step);
        draw(masks.entry(key).or_insert_with(|| rasterize(face, lookalike(ch), size, step)));
    });
}

fn font(face: Face) -> &'static Font {
    static FONTS: OnceLock<[Font; 3]> = OnceLock::new();
    let fonts = FONTS.get_or_init(|| {
        let files: [&[u8]; 3] = [
            include_bytes!("../assets/fonts/Sans.ttf"),
            include_bytes!("../assets/fonts/SansBold.ttf"),
            include_bytes!("../assets/fonts/SansMono.ttf"),
        ];
        files.map(|file| {
            let settings = FontSettings { scale: 100.0, ..FontSettings::default() };
            Font::from_bytes(file, settings).expect("the fonts are built in")
        })
    });
    &fonts[weight(face)]
}

/// False for characters that have to be shown as an empty box.
pub fn has_letter(face: Face, ch: char) -> bool {
    font(face).has_glyph(lookalike(ch))
}

/// Draws the letter [`STEPS`] times larger and gives every screen pixel the average of the
/// pixels in it.
fn rasterize(face: Face, ch: char, size: f32, step: i32) -> Mask {
    let (metrics, large) = font(face).rasterize(ch, size * STEPS as f32);
    let first_column = metrics.xmin + step;
    let first_row = -(metrics.ymin + metrics.height as i32);
    let (left, top) = (first_column.div_euclid(STEPS), first_row.div_euclid(STEPS));
    let (inset_x, inset_y) = (first_column.rem_euclid(STEPS), first_row.rem_euclid(STEPS));
    let steps = STEPS as usize;
    let (inset_x, inset_y) = (inset_x as usize, inset_y as usize);
    let width = (metrics.width + inset_x).div_ceil(steps);
    let height = (metrics.height + inset_y).div_ceil(steps);
    let mut sums = vec![0u32; width * height];
    for (index, coverage) in large.iter().enumerate() {
        let (x, y) = (index % metrics.width + inset_x, index / metrics.width + inset_y);
        sums[y / steps * width + x / steps] += u32::from(*coverage);
    }
    let coverage = sums.into_iter().map(|sum| (sum / (STEPS * STEPS) as u32) as u8).collect();
    Mask { left, top, width, coverage }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FACES: [Face; 3] = [Face::Sans, Face::SansBold, Face::SansMono];

    #[test]
    fn the_fonts_have_every_letter_of_the_table_at_its_width() {
        let is_drawn_as_lines = |ch: &char| "→←✓✗".contains(*ch);
        let extras = EXTRAS.iter().map(|(ch, _)| *ch).filter(|ch| !is_drawn_as_lines(ch));
        let letters: Vec<char> = (' '..='~').chain('¡'..='ÿ').chain(extras).collect();
        for face in FACES {
            // Soft hyphens are invisible.
            for ch in letters.iter().filter(|ch| **ch != '\u{ad}') {
                assert!(font(face).has_glyph(*ch), "{face:?} lacks {ch}");
                let in_font = font(face).metrics(*ch, 1000.0).advance_width;
                let in_table = advance(face, *ch) * 1000.0 / size();
                assert!((in_font - in_table).abs() < 1.0, "{ch} in {face:?} is {in_font}");
            }
        }
    }

    #[test]
    fn a_letter_moves_by_quarters_of_a_pixel() {
        let ink = |pen_x: f32| {
            let mut sums = (0.0, 0.0);
            with_mask(Face::Sans, 'l', 18.5, pen_x, |mask| {
                for (index, coverage) in mask.coverage.iter().enumerate() {
                    let column = mask.left as f32 + (index % mask.width) as f32 + 0.5;
                    sums.0 += f32::from(*coverage);
                    sums.1 += f32::from(*coverage) * column;
                }
            });
            (sums.0, sums.1 / sums.0)
        };
        let ((amount, middle), (moved_amount, moved_middle)) = (ink(3.0), ink(3.25));
        assert!((amount - moved_amount).abs() < amount * 0.01);
        assert!((moved_middle - middle - 0.25).abs() < 0.1);
    }
}
