//! A text while a person edits it: plain arithmetic on characters, without widgets.

use std::ops::Range;

use crate::ui::view_state::Caret;

pub struct TextEdit {
    chars: Vec<char>,
    position: usize,
    /// The other end of the selection.
    anchor: usize,
}

impl TextEdit {
    pub fn new(text: &str, caret: Caret) -> Self {
        let chars: Vec<char> = text.chars().collect();
        let (position, anchor) = (caret.position.min(chars.len()), caret.anchor.min(chars.len()));
        TextEdit { chars, position, anchor }
    }

    pub fn text(&self) -> String {
        self.chars.iter().collect()
    }

    pub fn caret(&self) -> Caret {
        Caret { position: self.position, anchor: self.anchor, scrolled_away: false }
    }

    pub fn len(&self) -> usize {
        self.chars.len()
    }

    pub fn selection(&self) -> Range<usize> {
        self.position.min(self.anchor)..self.position.max(self.anchor)
    }

    pub fn selected_text(&self) -> String {
        self.chars[self.selection()].iter().collect()
    }

    /// Moves the caret. `select` keeps the other end of the selection where it is.
    pub fn move_to(&mut self, position: usize, select: bool) {
        self.position = position.min(self.chars.len());
        if !select {
            self.anchor = self.position;
        }
    }

    pub fn select(&mut self, range: Range<usize>) {
        self.move_to(range.start, false);
        self.move_to(range.end, true);
    }

    /// Puts text in place of the selection.
    pub fn insert(&mut self, text: &str) {
        let selection = self.selection();
        let start = selection.start;
        self.chars.splice(selection, text.chars());
        self.move_to(start + text.chars().count(), false);
    }

    /// Deletes the selection, or without one everything between the caret and `position`.
    pub fn delete_to(&mut self, position: usize) {
        if self.selection().is_empty() {
            self.move_to(position, true);
        }
        self.insert("");
    }

    pub fn left(&self, by_word: bool) -> usize {
        if !by_word {
            return self.position.saturating_sub(1);
        }
        let mut at = self.position;
        while at > 0 && self.chars[at - 1].is_whitespace() {
            at -= 1;
        }
        at.checked_sub(1).map_or(0, |last| self.run_around(last).start)
    }

    pub fn right(&self, by_word: bool) -> usize {
        if !by_word {
            return (self.position + 1).min(self.len());
        }
        let is_space = |at: usize| self.chars.get(at).is_some_and(|ch| ch.is_whitespace());
        let mut at = self.position;
        if !is_space(at) {
            at = self.run_around(at).end;
        }
        while is_space(at) {
            at += 1;
        }
        at
    }

    /// The word that touches a position. Between two words it is the one on the right, and among
    /// spaces it is the spaces.
    pub fn word_around(&self, position: usize) -> Range<usize> {
        let is_word = |at: usize| self.chars.get(at).is_some_and(|ch| kind(*ch) == Kind::Word);
        match position.checked_sub(1) {
            Some(before) if !is_word(position) => self.run_around(before),
            _ => self.run_around(position),
        }
    }

    /// All letters, spaces or symbols that stand together with the one at this index.
    fn run_around(&self, at: usize) -> Range<usize> {
        let Some(ch) = self.chars.get(at) else { return self.len()..self.len() };
        let same = |other: &&char| kind(**other) == kind(*ch);
        let before = self.chars[..at].iter().rev().take_while(same).count();
        at - before..at + self.chars[at..].iter().take_while(same).count()
    }
}

#[derive(PartialEq)]
enum Kind {
    Word,
    Space,
    Symbol,
}

fn kind(ch: char) -> Kind {
    match ch {
        _ if ch.is_alphanumeric() || ch == '_' => Kind::Word,
        _ if ch.is_whitespace() => Kind::Space,
        _ => Kind::Symbol,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn edit(text: &str, position: usize) -> TextEdit {
        TextEdit::new(text, Caret { position, anchor: position, scrolled_away: false })
    }

    #[test]
    fn typing_replaces_the_selection() {
        let mut edit = edit("one two", 0);
        edit.select(4..7);
        assert_eq!(edit.selected_text(), "two");
        edit.insert("niño");
        assert_eq!((edit.text().as_str(), edit.caret().position), ("one niño", 8));
        assert!(edit.selection().is_empty());
    }

    #[test]
    fn deleting_takes_the_selection_or_one_side_of_the_caret() {
        let mut edit = edit("añb", 2);
        edit.delete_to(edit.left(false));
        assert_eq!((edit.text().as_str(), edit.caret().position), ("ab", 1));
        edit.delete_to(edit.right(false));
        assert_eq!((edit.text().as_str(), edit.caret().position), ("a", 1));
        edit.select(0..1);
        edit.delete_to(1);
        assert_eq!(edit.text(), "");
        edit.delete_to(edit.left(true));
        assert_eq!(edit.text(), "");
    }

    #[test]
    fn words_end_at_spaces_and_symbols() {
        let text = "let  big_fish = f(x);";
        let stops = |next: fn(&TextEdit) -> usize, mut at: usize| {
            let mut stops = Vec::new();
            loop {
                let next = next(&edit(text, at));
                if next == at {
                    return stops;
                }
                stops.push(next);
                at = next;
            }
        };
        assert_eq!(stops(|e| e.right(true), 0), [5, 14, 16, 17, 18, 19, 21]);
        assert_eq!(stops(|e| e.left(true), 21), [19, 18, 17, 16, 14, 5, 0]);
        assert_eq!(edit(text, 0).word_around(7), 5..13);
        assert_eq!(edit(text, 0).word_around(13), 5..13);
        assert_eq!(edit("", 0).word_around(3), 0..0);
    }

    #[test]
    fn a_caret_beyond_the_end_counts_as_the_end() {
        let mut edit = edit("ab", usize::MAX);
        edit.insert("c");
        assert_eq!((edit.text().as_str(), edit.caret().position), ("abc", 3));
    }
}
