//! Cuts the lines of a terminal into rows.

use std::ops::Range;

use os_core::UiNode;
use os_core::terminal::{Cursor, Ink};
use os_core::ui::{LineStyle, TerminalLine};
use os_look::text::shape;

use crate::ui::font::{Font, text_length};

/// The space between the last output and the Fix button.
const FIX_GAP: i32 = 12;

#[derive(Debug, Clone, PartialEq)]
pub struct TerminalRow {
    /// Bytes of the text.
    pub range: Range<usize>,
    pub style: LineStyle,
    /// The prompt goes up to here. It has a color of its own.
    pub prompt_end: usize,
    /// The parts in the colors of a program, in their order.
    pub inks: Vec<(Range<usize>, Ink)>,
}

/// Collects the lines and cuts them into rows. Terminals cut at the edge, also inside words, so
/// that tables and paths stay as they were written.
pub struct Text {
    pub text: String,
    pub rows: Vec<TerminalRow>,
    font: Font,
    width: i32,
    /// Where in `text` the typed part starts.
    pub typed_at: usize,
    fix_w: Option<i32>,
    /// The row of the Fix button, and how far it is from the left.
    pub fix: Option<(usize, i32)>,
    /// The row with the cursor of a running program, and how far it is from the left.
    pub cursor: Option<(usize, f32)>,
}

impl Text {
    pub fn new(font: Font, width: i32, fix_w: Option<i32>) -> Self {
        let text = String::new();
        Text { text, rows: Vec::new(), font, width, typed_at: 0, fix_w, fix: None, cursor: None }
    }

    pub fn write_all(&mut self, node: &UiNode) {
        let UiNode::Terminal { lines, prompt, value, busy, program, cursor, .. } = node else {
            return;
        };
        for (number, line) in lines.iter().enumerate() {
            let prompt_len = match line.style {
                LineStyle::Command => prompt_len(&line.text, prompt),
                _ => 0,
            };
            let first_row = self.rows.len();
            self.write(line, prompt_len);
            if let Some(Cursor { letter, .. }) = cursor.filter(|cursor| cursor.line == number) {
                self.cursor = self.place_of(first_row, letter);
            }
            self.text.push('\n');
        }
        if *program {
            // The person's keys go to the program, so there is nothing to type here.
            self.text.pop();
            self.typed_at = self.text.len();
            if self.rows.is_empty() {
                self.add_empty_row(LineStyle::Output);
            }
            return;
        }
        self.leave_room_for_fix();
        // While a command runs there is no prompt, but the next command can be written already.
        let before = if *busy || prompt.is_empty() { String::new() } else { format!("{prompt} ") };
        self.typed_at = self.text.len() + before.len();
        self.write(
            &TerminalLine::new(format!("{before}{value}"), LineStyle::Command),
            before.len(),
        );
        // The caret stands behind the last letter, where there may be no place left.
        let last = self.rows.last().map_or(0..0, |row| row.range.clone());
        let used = text_length(self.font, &self.text[last.clone()]);
        if !last.is_empty() && used + text_length(self.font, " ") > self.width as f32 {
            self.add_empty_row(LineStyle::Command);
        }
    }

    fn write(&mut self, line: &TerminalLine, prompt_len: usize) {
        let TerminalLine { text, style, .. } = line;
        let (style, first_row, line_start) = (*style, self.rows.len(), self.text.len());
        let mut start = line_start;
        let prompt_end = start + prompt_len;
        let inks = Vec::new;
        self.text.push_str(text);
        for paragraph in text.split('\n') {
            let end = start + paragraph.len();
            let letters = shape(paragraph, self.font);
            let first = start;
            let mut row_x = 0.0;
            for (at, letter) in paragraph.char_indices() {
                let ends = letters.x_at(at + letter.len_utf8());
                if ends - row_x > self.width as f32 && first + at > start {
                    self.rows.push(TerminalRow {
                        range: start..first + at,
                        style,
                        prompt_end,
                        inks: inks(),
                    });
                    (start, row_x) = (first + at, letters.x_at(at));
                }
            }
            self.rows.push(TerminalRow { range: start..end, style, prompt_end, inks: inks() });
            start = end + 1;
        }
        // The letters of a line are counted, and the rows have bytes.
        let byte_of = |letter: usize| {
            let at = text.char_indices().nth(letter).map_or(text.len(), |(at, _)| at);
            line_start + at
        };
        for ink in &line.colors {
            let colored = byte_of(ink.from)..byte_of(ink.to);
            for row in &mut self.rows[first_row..] {
                let start = colored.start.max(row.range.start);
                let end = colored.end.min(row.range.end);
                if start < end {
                    row.inks.push((start..end, *ink));
                }
            }
        }
    }

    /// The row of a letter in the line that starts in `row`, and how far it is from the left. It can
    /// be some places after the last letter.
    fn place_of(&self, mut row: usize, mut letter: usize) -> Option<(usize, f32)> {
        loop {
            let text = &self.text[self.rows.get(row)?.range.clone()];
            let count = text.chars().count();
            if letter < count || row + 1 == self.rows.len() {
                let before: String = text.chars().take(letter).collect();
                let after = letter.saturating_sub(count) as f32 * text_length(self.font, " ");
                return Some((row, text_length(self.font, &before) + after));
            }
            (row, letter) = (row + 1, letter - count);
        }
    }

    /// On the row of the last output, or below it when that is full.
    fn leave_room_for_fix(&mut self) {
        let Some(fix_w) = self.fix_w else { return };
        let last = self.rows.last().map_or(0..0, |row| row.range.clone());
        let x = text_length(self.font, &self.text[last]).ceil() as i32 + FIX_GAP;
        let fits = !self.rows.is_empty() && x + fix_w <= self.width;
        if !fits {
            self.add_empty_row(LineStyle::Output);
        }
        self.fix = Some((self.rows.len() - 1, if fits { x } else { 0 }));
    }

    fn add_empty_row(&mut self, style: LineStyle) {
        // Before the line break, if there is one: a selection up to here must not take it.
        let at = self.rows.last().map_or(0, |row| row.range.end);
        self.rows.push(TerminalRow { range: at..at, style, prompt_end: 0, inks: Vec::new() });
    }
}

/// How long the prompt of an earlier command is. It may have been in another folder.
fn prompt_len(line: &str, prompt: &str) -> usize {
    if !prompt.is_empty() && line.starts_with(&format!("{prompt} ")) {
        return prompt.len() + 1;
    }
    let first = line.split('\n').next().unwrap_or_default();
    first.find("$ ").map_or(0, |at| at + 2)
}
