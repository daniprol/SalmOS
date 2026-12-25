//! Fonts, and how wide a text is. HarfRust turns letters into glyphs with their places.

use std::borrow::Cow;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use harfrust::{Buffer, ShapeOptions, ShaperFont};
use serde::{Deserialize, Serialize};
use vello_cpu::peniko::{Blob, FontData};

macro_rules! faces {
    ($($name:ident = $file:literal),* $(,)?) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
        #[serde(rename_all = "snake_case")]
        pub enum Face { $($name),* }

        impl Face {
            fn bytes(self) -> &'static [u8] {
                match self {
                    $(Face::$name => include_bytes!(concat!("../fonts/", $file, ".ttf"))),*
                }
            }
        }
    };
}

faces! {
    Inter = "Inter-Regular", InterMedium = "Inter-Medium", InterSemi = "Inter-SemiBold",
    Geist = "Geist-Regular", GeistMedium = "Geist-Medium", GeistSemi = "Geist-SemiBold", GeistMono = "GeistMono",
    Roboto = "Roboto-Regular", RobotoMedium = "Roboto-Medium", RobotoMono = "RobotoMono",
    Noto = "NotoSans-Regular", NotoSemi = "NotoSans-SemiBold",
    Space = "SpaceGrotesk-Medium", SpaceBold = "SpaceGrotesk-Bold", Archivo = "ArchivoBlack",
    Comic = "ComicNeue-Regular", ComicBold = "ComicNeue-Bold", Bangers = "Bangers",
    Vera = "DejaVuCondensed", VeraBold = "DejaVuCondensed-Bold", VeraMono = "DejaVuMono", Fira = "FiraSans-Bold",
    JetBrains = "JetBrainsMono", Pixel = "Salm95", PixelBold = "Salm95-Bold",
}
impl Face {
    pub fn is_pixel(self) -> bool {
        matches!(self, Face::Pixel | Face::PixelBold)
    }
    pub fn cap_height(self) -> f32 {
        match self {
            Face::Pixel | Face::PixelBold => 9. / 11.,
            Face::Bangers => 0.72,
            _ => 0.71,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Font {
    pub face: Face,
    pub size: f32,
    /// Extra space between letters.
    #[serde(default)]
    pub track: f32,
}
pub const fn font(face: Face, size: f32) -> Font {
    Font { face, size, track: 0. }
}
impl Font {
    pub const fn track(mut self, t: f32) -> Font {
        self.track = t;
        self
    }
    pub const fn size(mut self, s: f32) -> Font {
        self.size = s;
        self
    }
}

/// Fonts that help out when a letter is missing.
const STAND_INS: [Face; 3] = [Face::Vera, Face::Inter, Face::JetBrains];
/// More texts than this are not remembered.
const MOST_RUNS: usize = 6000;

/// A glyph of a [`Run`].
#[derive(Debug, Clone, Copy)]
pub struct Glyph {
    pub face: Face,
    pub id: u32,
    /// Where it is drawn, and where the letter starts: an accent is drawn before its place.
    pub x: f32,
    pub start: f32,
    /// The byte of the text that it stands for.
    pub byte: usize,
}

/// One line of text, ready to be drawn.
#[derive(Debug, Default)]
pub struct Run {
    pub glyphs: Vec<Glyph>,
    pub width: f32,
}

impl Run {
    /// How far from the start the letter at this byte is.
    pub fn x_at(&self, byte: usize) -> f32 {
        let next = self.glyphs.partition_point(|glyph| glyph.byte < byte);
        self.glyphs.get(next).map_or(self.width, |glyph| glyph.start)
    }
}

struct Loaded {
    data: FontData,
    shaper: harfrust::Font,
    units: f32,
}

#[derive(Default)]
struct Fonts {
    loaded: HashMap<Face, Rc<Loaded>>,
    runs: HashMap<(String, Face, u32, u32), Rc<Run>>,
}

thread_local! {
    static FONTS: RefCell<Fonts> = RefCell::default();
}

/// The glyphs of a text without line breaks.
pub fn shape(text: &str, font: Font) -> Rc<Run> {
    FONTS.with_borrow_mut(|fonts| fonts.shape(text, font))
}

/// How wide a text is.
pub fn measure(text: &str, font: Font) -> f32 {
    shape(text, font).width
}

/// How many bytes of the start of a text fit in `width`. At least one letter, so that whoever
/// cuts a text into lines always moves on.
pub fn fitting(text: &str, font: Font, width: f32) -> usize {
    let run = shape(text, font);
    if run.width <= width {
        return text.len();
    }
    let ends = text.char_indices().map(|(at, letter)| at + letter.len_utf8());
    let mut fits = ends.clone().take_while(|end| run.x_at(*end) <= width);
    fits.by_ref().last().or(ends.clone().next()).unwrap_or(0)
}

/// The text, or its start with an ellipsis when it is wider than `width`.
pub fn shorten(text: &str, font: Font, width: f32) -> Cow<'_, str> {
    if measure(text, font) <= width {
        return Cow::Borrowed(text);
    }
    let room = width - measure("…", font);
    let end = fitting(text, font, room);
    if shape(text, font).x_at(end) > room {
        return Cow::Borrowed("");
    }
    Cow::Owned(format!("{}…", text[..end].trim_end()))
}

/// The font file, for the drawer of glyphs.
pub(crate) fn data(face: Face) -> FontData {
    FONTS.with_borrow_mut(|fonts| fonts.load(face).data.clone())
}

impl Fonts {
    fn load(&mut self, face: Face) -> Rc<Loaded> {
        let load = || {
            let shaper = harfrust::Font::new(face.bytes(), 0).expect("the font is built in");
            let data = FontData::new(Blob::new(Arc::new(face.bytes())), 0);
            Rc::new(Loaded { data, units: shaper.units_per_em() as f32, shaper })
        };
        self.loaded.entry(face).or_insert_with(load).clone()
    }

    fn shape(&mut self, text: &str, font: Font) -> Rc<Run> {
        let key = (text.to_string(), font.face, font.size.to_bits(), font.track.to_bits());
        if let Some(run) = self.runs.get(&key) {
            return run.clone();
        }
        let mut run = Run::default();
        self.add(&mut run, text, 0, font, &STAND_INS);
        let run = Rc::new(run);
        if self.runs.len() >= MOST_RUNS {
            self.runs.clear();
        }
        self.runs.insert(key, run.clone());
        run
    }

    /// Adds the part of a text that starts at the byte `from`. The letters that the font doesn't
    /// have are left to the next one.
    fn add(&mut self, run: &mut Run, text: &str, from: usize, font: Font, others: &[Face]) {
        let loaded = self.load(font.face);
        let scale = font.size / loaded.units;
        let mut letters = Buffer::new();
        letters.push_str(text);
        letters.guess_segment_properties();
        let shaper = ShaperFont::new(&loaded.shaper);
        if harfrust::shape(&shaper, &mut letters, ShapeOptions::default()).is_err() {
            return;
        }
        let glyphs: Vec<_> = letters.glyph_infos().iter().zip(letters.glyph_positions()).collect();
        let mut next = 0;
        while let Some((info, place)) = glyphs.get(next) {
            if let (0, Some((other, rest))) = (info.glyph_id, others.split_first()) {
                let known = glyphs[next..].iter().position(|(info, _)| info.glyph_id != 0);
                next = known.map_or(glyphs.len(), |known| next + known);
                let end = glyphs.get(next).map_or(text.len(), |(info, _)| info.cluster as usize);
                let start = info.cluster as usize;
                if let Some(missing) = text.get(start..end) {
                    self.add(run, missing, from + start, Font { face: *other, ..font }, rest);
                }
                continue;
            }
            run.glyphs.push(Glyph {
                face: font.face,
                id: info.glyph_id,
                x: run.width + place.x_offset as f32 * scale,
                start: run.width,
                byte: from + info.cluster as usize,
            });
            run.width += place.x_advance as f32 * scale + font.track;
            next += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZE: Font = font(Face::Geist, 13.5);

    #[test]
    fn letters_start_where_the_ones_before_them_end() {
        let run = shape("Añé!", SIZE);
        assert_eq!((run.x_at(0), run.x_at(99)), (0.0, run.width));
        assert!((run.x_at("Añ".len()) - measure("Añ", SIZE)).abs() < 0.5);
    }

    #[test]
    fn long_text_is_shortened_to_the_width() {
        let short = shorten("a long name of a file", SIZE, 60.0);
        assert!(short.ends_with('…') && measure(&short, SIZE) <= 60.0, "{short}");
        assert_eq!(shorten("short", SIZE, 60.0), "short");
        assert_eq!(shorten("short", SIZE, 3.0), "");
        assert_eq!(fitting("éa", SIZE, 0.0), "é".len());
    }

    #[test]
    fn other_fonts_help_out_when_a_letter_is_missing() {
        let run = shape("a → b", font(Face::Pixel, 11.0));
        assert!(run.glyphs.iter().all(|glyph| glyph.id != 0));
        assert!(run.glyphs.iter().any(|glyph| glyph.face != Face::Pixel));
        assert_eq!(run.glyphs.last().unwrap().byte, "a → ".len());
    }
}
