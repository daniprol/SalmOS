//! Lines as plain words, for whoever reads and writes only texts, such as an agent. A row has tabs between its cells,
//! and a picture is `[picture 1]`. What they write back becomes the same signs and pictures again.

use super::cells::{BREAK, CELL, PARAGRAPH};
use super::lists::InList;
use super::objects::Object;
use super::{Line, LineKind};

/// Signs that a text never has, and what stands for them. The first one counts only in rows.
const SIGNS: [(char, char); 3] = [(CELL, '\t'), (PARAGRAPH, '¶'), (BREAK, '⏎')];

impl Line {
    pub fn in_words(&self) -> String {
        let mut words = String::with_capacity(self.text.len());
        for letter in self.text.chars() {
            if let Some((_, sign)) = SIGNS.iter().find(|(it, _)| *it == letter) {
                words.push(*sign);
            } else if let Some((object, number)) = Object::with_number(letter) {
                words.push_str(&format!("[{} {}]", object.name(), number + 1));
            } else {
                words.push(letter);
            }
        }
        words
    }

    /// The text for the clipboard, which other programs read too.
    pub fn copied(&self) -> String {
        let letters = self.text.chars().filter(|letter| Object::of(*letter).is_none());
        let as_text = |letter| match letter {
            CELL => '\t',
            PARAGRAPH => ' ',
            BREAK => '\n',
            letter => letter,
        };
        letters.map(as_text).collect()
    }

    /// Takes out what only the file has that it is from: pictures, comments and the number of a list.
    pub fn forget_file(&mut self) {
        self.comments.clear();
        while let Some(at) = self.text.chars().position(|letter| Object::of(letter).is_some()) {
            let mut before = self.split_at(at).0;
            before.append(self.split_at(at + 1).1);
            (self.text, self.marks) = (before.text, before.marks);
        }
        self.list = InList { level: self.list.level, ..InList::default() };
    }

    /// The other way around, for a line that somebody wrote in the place of `old` lines of a `document`.
    pub(super) fn read_words(&mut self, old: &[Line], document: &[Line]) {
        // A person writes the real signs, and an agent never does.
        if self.text.contains(CELL) {
            return;
        }
        let is_row = |line: &Line| line.kind == LineKind::Row;
        let is_in_table = is_row(self) || self.is_bare() && old.iter().any(is_row);
        for (letter, sign) in SIGNS {
            if letter == BREAK || is_in_table {
                self.text = self.text.replace(sign, &letter.to_string());
            }
        }
        let is_there = |letter| document.iter().any(|line| line.text.contains(letter));
        let mut text = String::new();
        let mut rest = self.text.as_str();
        while let Some((before, after)) = rest.split_once('[') {
            text.push_str(before);
            let object = after.split_once(']').and_then(|(name, after)| {
                Some((Object::named(name).filter(|letter| is_there(*letter))?, after))
            });
            match object {
                Some((letter, after)) => {
                    text.push(letter);
                    rest = after;
                }
                None => {
                    text.push('[');
                    rest = after;
                }
            }
        }
        self.text = text + rest;
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Step, text_of};
    use super::*;

    #[test]
    fn a_copy_for_other_files_has_no_pictures() {
        let picture = Object::Picture.letter(1).unwrap();
        let mut line = Line::from(&*format!("a{picture}b{CELL}c"));
        assert_eq!(line.copied(), "ab\tc");
        line.forget_file();
        assert_eq!(line.text, format!("ab{CELL}c"));
    }

    #[test]
    fn an_agent_can_change_what_is_no_text() {
        let picture = Object::Picture.letter(1).unwrap();
        let row = |text: &str| Line { kind: LineKind::Row, origin: Some(3), ..Line::from(text) };
        let document = vec![
            Line { origin: Some(1), ..Line::from(&*format!("see{BREAK}{picture}")) },
            row(&format!("a{CELL}b{PARAGRAPH}c")),
        ];
        let words: Vec<String> = document.iter().map(Line::in_words).collect();
        assert_eq!(words, ["see⏎[picture 2]", "a\tb¶c"]);
        let changed = |at: usize, new: &[&str]| {
            let old = vec![Line::from(&*words[at])];
            let new = new.iter().map(|text| Line::from(*text)).collect();
            let mut lines = document.clone();
            Step::Lines { at, old, new }.filled_in(&document).apply(&mut lines).unwrap();
            lines
        };
        let lines = changed(0, &["[picture 2] and [picture 1]"]);
        assert_eq!(lines[0].text, format!("{picture} and [picture 1]"), "there is no other one");
        let lines = changed(1, &["a\tx", "new\ty"]);
        assert_eq!(text_of(&lines[1..]), format!("a{CELL}x\nnew{CELL}y"));
        let kinds: Vec<_> = lines.iter().map(|line| (line.kind, line.origin)).collect();
        let (one, three) = (Some(1), Some(3));
        assert_eq!(kinds, [(LineKind::Plain, one), (LineKind::Row, three), (LineKind::Row, None)]);
    }
}
