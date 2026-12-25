//! What a terminal shows, worked out from the output of a program. The crate `vt100` understands
//! the codes for colors and cursor movement. Here its cells become lines.

use std::num::NonZeroU16;

use os_core::terminal::{Cursor, Ink, InkColor};
use os_core::ui::{LineStyle, TerminalLine};
use serde::Serialize;
use vt100::{Callbacks, Cell, Color, Parser};

/// How many rows are kept above those that the program can still change.
const KEPT_ROWS: usize = 500;
/// A longer line is cut in two, so that no line is endless.
const MAX_LINE: usize = 2000;
/// Colors 16 to 231 are a cube with these steps of red, green and blue.
const CUBE: [u32; 6] = [0, 95, 135, 175, 215, 255];

/// Everything that a command shows at one moment: the payload of `shell_output`.
#[derive(Debug, Clone, PartialEq, Default, Serialize)]
pub struct Screen {
    pub lines: Vec<TerminalLine>,
    /// `None` when the program hides it.
    pub cursor: Option<Cursor>,
    /// The program has the whole terminal for itself, like an editor. What was there before comes
    /// back when it ends.
    pub full_screen: bool,
}

pub struct Emulator(Parser<Answers>);

/// Programs can ask the terminal something. These are the answers that wait to be sent.
#[derive(Default)]
struct Answers(Vec<u8>);

impl Callbacks for Answers {
    fn unhandled_csi(
        &mut self,
        screen: &mut vt100::Screen,
        mark: Option<u8>,
        _: Option<u8>,
        params: &[&[u16]],
        code: char,
    ) {
        match (mark, params, code) {
            // Where is the cursor?
            (None, [[6]], 'n') => {
                let (row, col) = screen.cursor_position();
                self.0.extend(format!("\x1b[{};{}R", row + 1, col + 1).bytes());
            }
            (None, [[5]], 'n') => self.0.extend(b"\x1b[0n"),
            // Who are you? A terminal with colors.
            (None, [[0]] | [], 'c') => self.0.extend(b"\x1b[?62;22c"),
            _ => {}
        }
    }
}

impl Emulator {
    pub fn new(cols: u16, rows: u16) -> Self {
        let (rows, cols) = (at_least_one(rows), at_least_one(cols));
        Emulator(Parser::new_with_callbacks(rows, cols, KEPT_ROWS, Answers::default()))
    }

    /// Takes in what the program wrote. Returns the answers to what it asked.
    pub fn read(&mut self, output: &[u8]) -> Vec<u8> {
        self.0.process(output);
        std::mem::take(&mut self.0.callbacks_mut().0)
    }

    pub fn resize(&mut self, cols: u16, rows: u16) {
        self.0.set_size(at_least_one(rows), at_least_one(cols));
    }

    /// Whether the arrow keys have their other codes, and whether pasted text gets marks.
    pub fn switches(&self) -> (bool, bool) {
        (self.0.screen().application_cursor(), self.0.screen().bracketed_paste())
    }

    /// What is on the screen now. After the end of the command, the line below its output is not part
    /// of it.
    pub fn screen(&mut self, has_ended: bool) -> Screen {
        let full_screen = self.0.screen().alternate_screen();
        let mut picture = Picture { joins_rows: !full_screen, ..Picture::default() };
        let kept = self.0.screen().scrollback_len();
        let rows = usize::from(self.0.screen().size().0.get());
        // The rows above can only be read by scrolling there, one page after the other.
        for first in (0..kept).step_by(rows) {
            self.0.screen_mut().set_scrollback(kept - first);
            for row in 0..rows.min(kept - first) {
                picture.add_row(self.0.screen(), row as u16);
            }
        }
        self.0.screen_mut().set_scrollback(0);
        let screen = self.0.screen();
        let (cursor_row, cursor_col) = screen.cursor_position();
        let mut cursor = Cursor { line: 0, letter: 0 };
        for row in 0..rows as u16 {
            let start = picture.add_row(screen, row);
            if row == cursor_row {
                let before = (0..cursor_col).filter(|col| letter_at(screen, row, *col).is_some());
                cursor = Cursor { letter: start.letter + before.count(), ..start };
            }
        }
        let mut lines = picture.lines;
        if !full_screen {
            let written = lines.iter().rposition(|line| !line.text.is_empty());
            let is_empty_below = has_ended && cursor.letter == 0;
            let used = cursor.line + usize::from(!is_empty_below);
            lines.truncate(used.max(written.map_or(0, |last| last + 1)));
        }
        let cursor = Some(cursor).filter(|_| !screen.hide_cursor());
        Screen { lines, cursor, full_screen }
    }
}

/// Collects rows of cells as lines. A long line of output fills several rows. It becomes one line
/// again, because the window may be wider or narrower than the terminal.
#[derive(Default)]
struct Picture {
    lines: Vec<TerminalLine>,
    joins_rows: bool,
    /// The next row belongs to the last line.
    goes_on: bool,
}

impl Picture {
    /// Returns the place where the row starts.
    fn add_row(&mut self, screen: &vt100::Screen, row: u16) -> Cursor {
        let last = self.lines.last().filter(|_| self.goes_on).map(|line| line.text.chars().count());
        let letter = last.filter(|letters| *letters < MAX_LINE).unwrap_or(0);
        if letter == 0 {
            self.lines.push(TerminalLine::new("", LineStyle::Output));
        }
        self.goes_on = self.joins_rows && screen.row_wrapped(row);
        let line = self.lines.len() - 1;
        let cols = screen.size().1.get();
        let mut cells: Vec<&Cell> =
            (0..cols).filter_map(|col| letter_at(screen, row, col)).collect();
        if !self.goes_on {
            let last = cells.iter().rposition(|cell| {
                !cell.contents().trim().is_empty() || ink(cell).is_some_and(|ink| ink.has_ground())
            });
            cells.truncate(last.map_or(0, |last| last + 1));
        }
        let TerminalLine { text, colors, .. } = &mut self.lines[line];
        for (at, cell) in (letter..).zip(cells) {
            // A cell can hold a letter with its accents. One letter for each keeps the places right.
            text.push(cell.contents().chars().next().unwrap_or(' '));
            let Some(new) = ink(cell) else { continue };
            match colors.last_mut() {
                Some(ink) if ink.to == at && (Ink { from: 0, to: 0, ..*ink }) == new => ink.to += 1,
                _ => colors.push(Ink { from: at, to: at + 1, ..new }),
            }
        }
        Cursor { line, letter }
    }
}

/// `None` for the second half of a wide letter.
fn letter_at(screen: &vt100::Screen, row: u16, col: u16) -> Option<&Cell> {
    screen.cell(row, col).filter(|cell| !cell.is_wide_continuation())
}

/// The colors of a cell, without its place. `None` when they are the theme's.
fn ink(cell: &Cell) -> Option<Ink> {
    let text = match cell.fgcolor() {
        // Bold letters have always been bright too.
        Color::Idx(index @ 0..8) if cell.bold() => Some(InkColor::Named(index + 8)),
        other => color(other),
    };
    let ink = Ink { from: 0, to: 0, text, ground: color(cell.bgcolor()), inverse: cell.inverse() };
    (ink.text.is_some() || ink.has_ground()).then_some(ink)
}

fn color(color: Color) -> Option<InkColor> {
    let rgb = |red: u32, green: u32, blue: u32| InkColor::Rgb(red << 16 | green << 8 | blue);
    match color {
        Color::Default => None,
        Color::Idx(index @ 0..16) => Some(InkColor::Named(index)),
        Color::Idx(index @ 16..232) => {
            let step = |size: u8| CUBE[usize::from((index - 16) / size % 6)];
            Some(rgb(step(36), step(6), step(1)))
        }
        Color::Idx(index) => {
            let grey = 8 + u32::from(index - 232) * 10;
            Some(rgb(grey, grey, grey))
        }
        Color::Rgb(red, green, blue) => Some(rgb(red.into(), green.into(), blue.into())),
    }
}

fn at_least_one(size: u16) -> NonZeroU16 {
    NonZeroU16::new(size).unwrap_or(NonZeroU16::MIN)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The lines after this output, in a terminal of 10 columns and 3 rows.
    fn shown(output: &str) -> Vec<String> {
        let mut emulator = Emulator::new(10, 3);
        emulator.read(output.as_bytes());
        emulator.screen(true).lines.into_iter().map(|line| line.text).collect()
    }

    #[test]
    fn output_becomes_lines() {
        for (output, expected) in [
            ("one\r\n\r\ntwo\r\n", &["one", "", "two"][..]),
            ("a\r\nb\r\nc\r\nd\r\ne\r\nf\r\ng", &["a", "b", "c", "d", "e", "f", "g"]),
            ("a line of 20 letters\r\nx", &["a line of 20 letters", "x"]),
            ("10%\r50%\r100%\r\n", &["100%"]),
            ("one\r\ntwo\r\n\x1b[2Anew", &["new", "two"]),
            ("日本 ok", &["日本 ok"]),
            ("\r\n", &[""]),
            ("", &[]),
        ] {
            assert_eq!(shown(output), expected, "{output:?}");
        }
    }

    #[test]
    fn colors_are_named_or_exact() {
        let mut emulator = Emulator::new(40, 3);
        emulator
            .read(b"no \x1b[31mred \x1b[1;32mgreen\x1b[0m \x1b[38;5;208mx\x1b[0;7m on \x1b[0m end");
        let line = &emulator.screen(false).lines[0];
        assert_eq!(line.text, "no red green x on  end");
        let ink = |from, to, text, inverse| Ink { from, to, text, ground: None, inverse };
        let expected = [
            ink(3, 7, Some(InkColor::Named(1)), false),
            ink(7, 12, Some(InkColor::Named(10)), false),
            ink(13, 14, Some(InkColor::Rgb(0xff8700)), false),
            ink(14, 18, None, true),
        ];
        assert_eq!(line.colors, expected);
    }

    #[test]
    fn the_cursor_is_where_the_next_letter_goes() {
        let mut emulator = Emulator::new(10, 3);
        emulator.read("a line of 20 letters\r\nName: ".as_bytes());
        assert_eq!(emulator.screen(false).cursor, Some(Cursor { line: 1, letter: 6 }));
        emulator.read(b"\x1b[?25l");
        assert_eq!(emulator.screen(false).cursor, None);
    }

    #[test]
    fn a_program_can_have_the_whole_terminal_and_gives_it_back() {
        let mut emulator = Emulator::new(10, 3);
        emulator.read(b"before\r\n\x1b[?1049h\x1b[2;3Hedit");
        let screen = emulator.screen(false);
        assert!(screen.full_screen);
        let lines: Vec<_> = screen.lines.iter().map(|line| line.text.as_str()).collect();
        assert_eq!(lines, ["", "  edit", ""]);
        emulator.read(b"\x1b[?1049l");
        assert_eq!(emulator.screen(true).lines[0].text, "before");
    }

    #[test]
    fn a_program_that_asks_gets_an_answer() {
        let mut emulator = Emulator::new(10, 3);
        assert_eq!(emulator.read(b"ab\x1b[6n"), b"\x1b[1;3R");
        assert_eq!(emulator.read(b"plain"), b"");
    }
}
