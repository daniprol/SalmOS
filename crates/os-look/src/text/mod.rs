//! Fonts, and how wide a text is. HarfRust turns letters into glyphs with their places.

use std::borrow::Cow;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use harfrust::font::glyph::bitmap::BitmapSource;
use vello_cpu::peniko::{Blob, FontData};

mod face;
mod installed;
mod line;
mod pieces;
mod scripts;
mod tables;

pub use face::{Face, Font, font};
use installed::Installed;

/// More texts than this are not remembered.
const MOST_RUNS: usize = 6000;

/// Where a glyph is from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Source {
    BuiltIn(Face),
    /// A font of this computer, for letters that no built-in font has.
    Installed(usize),
}

/// A glyph of a [`Run`].
#[derive(Debug, Clone, Copy)]
pub struct Glyph {
    pub source: Source,
    pub id: u32,
    /// Where it is drawn, from the start of the line and up from its baseline.
    pub x: f32,
    pub up: f32,
    /// The byte of the text that it stands for.
    pub byte: usize,
}

/// One line of text, ready to be drawn.
#[derive(Debug, Default)]
pub struct Run {
    /// From left to right, which is not the order of the text in Arabic or Hebrew.
    pub glyphs: Vec<Glyph>,
    pub width: f32,
    /// Where each letter starts in the text, and how wide the text before it is.
    starts: Vec<(usize, f32)>,
}

impl Run {
    /// How wide the text before this byte is. In text from left to right the letter is there.
    pub fn x_at(&self, byte: usize) -> f32 {
        let next = self.starts.partition_point(|(start, _)| *start < byte);
        self.starts.get(next).map_or(self.width, |(_, x)| *x)
    }

    /// Where the letter at this byte ends. Accents belong to their letter, and an emoji can be made of
    /// many characters. `None` in the last letter.
    pub fn letter_end(&self, byte: usize) -> Option<usize> {
        let next = self.starts.partition_point(|(start, _)| *start <= byte);
        self.starts.get(next).map(|(start, _)| *start)
    }
}

/// A font that was read.
pub(crate) struct Loaded {
    pub data: FontData,
    pub has_colours: bool,
    shaper: harfrust::Font,
    units: f32,
}

#[derive(Default)]
struct Fonts {
    loaded: HashMap<Source, Rc<Loaded>>,
    installed: Installed,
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
    let least = run.letter_end(0).unwrap_or(text.len());
    let (mut before, mut room) = (text.len(), width);
    loop {
        let fits = |(byte, x): &&(usize, f32)| *byte < before && *x <= room;
        let end = run.starts.iter().take_while(fits).last().map_or(0, |(byte, _)| *byte);
        if end <= least {
            return least;
        }
        // A letter can be wider at the end than before others, above all in Arabic.
        let over = measure(&text[..end], font) - width;
        if over <= 0.0 {
            return end;
        }
        (before, room) = (end, room - over);
    }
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

/// The file of a font, for documents that have it inside.
pub fn bytes_of(source: Source) -> Option<Vec<u8>> {
    loaded(source).map(|font| font.data.data.data().to_vec())
}

/// The font of a glyph, for the one who draws it.
pub(crate) fn loaded(source: Source) -> Option<Rc<Loaded>> {
    FONTS.with_borrow_mut(|fonts| fonts.load(source))
}

impl Fonts {
    fn load(&mut self, source: Source) -> Option<Rc<Loaded>> {
        if let Some(loaded) = self.loaded.get(&source) {
            return Some(loaded.clone());
        }
        let loaded = Rc::new(match source {
            Source::BuiltIn(face) => Loaded::new(
                Blob::new(Arc::new(face.bytes())),
                harfrust::Font::new(face.bytes(), 0)?,
            ),
            Source::Installed(number) => {
                let bytes = Arc::new(std::fs::read(self.installed.path(number)?).ok()?);
                let shared: Arc<dyn AsRef<[u8]> + Send + Sync> = bytes.clone();
                Loaded::new(Blob::new(bytes), harfrust::Font::new(shared, 0)?)
            }
        });
        self.loaded.insert(source, loaded.clone());
        Some(loaded)
    }

    fn shape(&mut self, text: &str, font: Font) -> Rc<Run> {
        let key = (text.to_string(), font.face, font.size.to_bits(), font.track.to_bits());
        if let Some(run) = self.runs.get(&key) {
            return run.clone();
        }
        let run = Rc::new(self.line(text, font));
        if self.runs.len() >= MOST_RUNS {
            self.runs.clear();
        }
        self.runs.insert(key, run.clone());
        run
    }
}

impl Loaded {
    fn new(data: Blob<u8>, shaper: harfrust::Font) -> Loaded {
        let pictures = shaper.bitmap_strikes().source();
        let has_colours = !shaper.color_glyphs().is_empty()
            || matches!(pictures, Some(BitmapSource::Sbix | BitmapSource::Cbdt));
        Loaded {
            data: FontData::new(data, 0),
            has_colours,
            units: shaper.units_per_em() as f32,
            shaper,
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
        assert!(run.glyphs.iter().any(|glyph| glyph.source != Source::BuiltIn(Face::Pixel)));
        assert_eq!(run.glyphs.last().unwrap().byte, "a → ".len());
    }

    /// Cuts a text into lines, as widgets do it.
    fn lines(text: &str, width: f32) -> Vec<&str> {
        let (mut lines, mut rest) = (Vec::new(), text);
        while !rest.is_empty() {
            let (line, after) = rest.split_at(fitting(rest, SIZE, width));
            assert!(!line.is_empty(), "it moves on");
            let least = shape(line, SIZE).letter_end(0);
            assert!(least.is_none() || measure(line, SIZE) <= width, "{line:?} is too wide");
            (lines, rest) = ([lines, vec![line]].concat(), after);
        }
        lines
    }

    #[test]
    fn what_fits_really_fits_in_every_script() {
        let mixed = "Re: AVAT שלום עולם, مرحبا بالعالم 24 中文 ไทย नमस्ते 👩\u{200d}💻 fi";
        for width in [0.0, 1.0, 13.0, 40.0, 41.5, 90.0, 300.0] {
            assert_eq!(lines(mixed, width).concat(), mixed);
        }
        assert_eq!(lines("👩\u{200d}💻👋🏽e\u{301}x", 0.0), ["👩\u{200d}💻", "👋🏽", "e\u{301}", "x"]);
    }

    #[test]
    fn text_that_wants_to_do_harm_is_only_text() {
        let texts = [
            "a".to_string() + &"\u{301}\u{489}".repeat(5000),
            "👩\u{200d}".repeat(5000),
            "\u{202e}a\u{202d}ש".repeat(200),
            "\u{2067}א(".repeat(200) + &"\u{2069})".repeat(200),
            "\u{7}\u{0}\u{1b}\u{200d}\u{fe0f}\u{202c}".to_string(),
        ];
        for text in texts {
            assert_eq!(lines(&text, 60.0).concat(), text);
            assert!(measure(&shorten(&text, SIZE, 60.0), SIZE) <= 60.0);
        }
    }
}
