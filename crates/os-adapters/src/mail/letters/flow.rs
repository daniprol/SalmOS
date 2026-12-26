//! Puts pieces of text together to the parts of a letter: joins words, and knows where a line and where a
//! paragraph ends.

use os_core::mail::{LetterPart, LetterWords};

use super::clean::{self, is_turn};

/// No letter that a person reads is longer. What comes after it is only in the original.
const MOST_LETTERS: usize = 1_000_000;

/// More marks for the direction in a row do nothing.
const MOST_TURNS: usize = 8;

/// How a piece of text looks.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Look {
    pub strong: bool,
    pub link: Option<String>,
}

/// What the text that comes next is a part of.
#[derive(Debug, Clone, Default, PartialEq)]
pub enum Block {
    #[default]
    Paragraph,
    Heading,
    Item {
        depth: usize,
        mark: String,
    },
}

/// What is between the last word and the next one.
#[derive(Debug, Clone, Copy, Default, PartialEq, PartialOrd)]
enum Gap {
    #[default]
    None,
    Space,
    Line,
    Paragraph,
}

#[derive(Debug, Default)]
pub struct Flow {
    parts: Vec<LetterPart>,
    words: Vec<LetterWords>,
    pub block: Block,
    gap: Gap,
    /// Marks for the direction that belong to the next letter.
    turns: String,
    /// Nothing is in this line yet but maybe spaces.
    line_is_empty: bool,
    /// The line has a space that a person put there to keep it empty.
    has_blank: bool,
    pub written: usize,
}

impl Flow {
    /// For a part of the same letter, so that the limit counts for both.
    pub fn after(written: usize) -> Flow {
        Flow { line_is_empty: true, written, ..Flow::default() }
    }

    pub fn is_full(&self) -> bool {
        self.written > MOST_LETTERS
    }

    /// Words of a text in which spaces and lines mean nothing more than a space.
    pub fn text(&mut self, text: &str, look: &Look) {
        for letter in text.chars() {
            if letter.is_whitespace() {
                self.has_blank |= letter == '\u{a0}';
                self.gap = if self.gap < Gap::Space { Gap::Space } else { self.gap };
            } else if is_turn(letter) {
                self.turn(letter);
            } else {
                self.letter(letter, look);
            }
        }
    }

    /// A mark for the direction is no letter: a line with nothing else is empty.
    fn turn(&mut self, mark: char) {
        let place = match self.words.last_mut() {
            Some(last) if self.gap == Gap::None => &mut last.text,
            _ => &mut self.turns,
        };
        let count = place.chars().rev().take_while(|it| is_turn(*it)).count();
        if count < MOST_TURNS && !place.ends_with(mark) {
            place.push(mark);
        }
    }

    fn letter(&mut self, letter: char, look: &Look) {
        if self.is_full() {
            return;
        }
        match std::mem::take(&mut self.gap) {
            Gap::Paragraph => self.flush(),
            Gap::Line => self.between('\n', look),
            Gap::Space => self.between(' ', look),
            Gap::None => {}
        }
        (self.line_is_empty, self.has_blank) = (false, false);
        self.written += 1;
        let mut text = std::mem::take(&mut self.turns);
        text.push(letter);
        match self.words.last_mut() {
            Some(last) if last.strong == look.strong && last.link == look.link => {
                last.text += &text;
            }
            _ => {
                self.words.push(LetterWords { text, strong: look.strong, link: look.link.clone() })
            }
        }
    }

    /// A space or a line break after the words that are there, outside of links and strong words.
    fn between(&mut self, letter: char, next: &Look) {
        let Some(last) = self.words.last_mut() else { return };
        let is_same = last.link == next.link && last.strong == next.strong;
        let is_plain = last.link.is_none() && !last.strong;
        if is_plain || is_same && (letter == ' ' || last.link.is_none()) {
            last.text.push(letter);
        } else {
            self.words.push(LetterWords { text: letter.into(), ..Default::default() });
        }
    }

    /// `<br>`: two of them make a paragraph.
    pub fn line_break(&mut self) {
        let gap = if self.line_is_empty { Gap::Paragraph } else { Gap::Line };
        self.end_line(gap);
    }

    /// The start or the end of something with lines of its own, but no space around it.
    pub fn new_line(&mut self) {
        if !self.line_is_empty {
            self.end_line(Gap::Line);
        } else if self.has_blank {
            self.end_line(Gap::Paragraph);
        }
    }

    pub fn new_paragraph(&mut self) {
        self.end_line(Gap::Paragraph);
    }

    fn end_line(&mut self, gap: Gap) {
        self.gap = if self.gap < gap { gap } else { self.gap };
        // They would turn the next line around.
        self.turns.clear();
        (self.line_is_empty, self.has_blank) = (true, false);
    }

    /// Ends what is there, and starts something else.
    pub fn start(&mut self, block: Block) {
        self.flush();
        self.block = block;
    }

    pub fn push(&mut self, part: LetterPart) {
        self.flush();
        // A line at the start or two of them separate nothing.
        if part != LetterPart::Line || !matches!(self.parts.last(), None | Some(LetterPart::Line)) {
            self.parts.push(part);
        }
    }

    fn flush(&mut self) {
        (self.gap, self.line_is_empty, self.has_blank) = (Gap::None, true, false);
        let words = std::mem::take(&mut self.words);
        if words.is_empty() {
            return;
        }
        self.parts.push(match &mut self.block {
            Block::Paragraph => LetterPart::Paragraph { words },
            Block::Heading => LetterPart::Heading { words },
            Block::Item { depth, mark } => {
                LetterPart::Item { depth: *depth, mark: std::mem::take(mark), words }
            }
        });
    }

    pub fn finish(mut self) -> Vec<LetterPart> {
        self.flush();
        while self.parts.last() == Some(&LetterPart::Line) {
            self.parts.pop();
        }
        self.parts
    }
}

/// Words with their links found.
pub fn words(text: &str, strong: bool) -> Vec<LetterWords> {
    let pieces = super::links::find(text).into_iter();
    pieces.map(|(text, link)| LetterWords { text: text.into(), strong, link }).collect()
}

/// Finds the addresses in a text that the sender made no links of.
pub fn find_links(parts: &mut [LetterPart]) {
    for part in parts {
        match part {
            LetterPart::Heading { words: known }
            | LetterPart::Paragraph { words: known }
            | LetterPart::Item { words: known, .. } => {
                let old = std::mem::take(known);
                for piece in old {
                    if piece.link.is_some() {
                        known.push(piece);
                    } else {
                        known.extend(words(&piece.text, piece.strong));
                    }
                }
            }
            LetterPart::Quote { parts } => find_links(parts),
            LetterPart::Code { .. } | LetterPart::Line => {}
        }
    }
}

pub fn text_of(words: &[LetterWords]) -> String {
    words.iter().map(|it| it.text.as_str()).collect()
}

/// The words of all parts, one line for each. Without what older letters said, unless `quotes`.
pub fn all_text(parts: &[LetterPart], quotes: bool) -> String {
    let mut text = String::new();
    for part in parts {
        let line = match part {
            LetterPart::Heading { words } | LetterPart::Paragraph { words } => text_of(words),
            LetterPart::Item { mark, words, .. } if mark.is_empty() => text_of(words),
            LetterPart::Item { mark, words, .. } => format!("{mark} {}", text_of(words)),
            LetterPart::Code { text } => text.clone(),
            LetterPart::Quote { parts } if quotes => all_text(parts, true),
            LetterPart::Quote { .. } | LetterPart::Line => continue,
        };
        if !text.is_empty() {
            text.push('\n');
        }
        text += &line;
    }
    text
}

/// Code as it is, without the empty lines around it.
pub fn code(text: &str) -> Option<LetterPart> {
    let text = clean::clean_text(text);
    let text = text.trim_end().trim_start_matches(['\n']);
    (!text.trim().is_empty()).then(|| LetterPart::Code { text: text.into() })
}
