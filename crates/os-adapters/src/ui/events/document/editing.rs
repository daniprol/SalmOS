//! What the keys do to a text of many lines: plain arithmetic on lines and letters, without widgets.

use os_core::document::{put, selected_text};
use os_core::{DocumentLook, Line, LineKind, Seen, Selection, Spot, Step};

use crate::ui::events::text::TextEdit;
use crate::ui::view_state::Caret;

/// How far Tab goes in a file where nobody has gone in yet.
const USUAL_INDENT: usize = 4;
/// So many lines are looked at to learn how a file goes in.
const LINES_TO_LEARN: usize = 500;

/// Somebody who works in a document.
pub struct Editing<'s> {
    pub seen: &'s Seen,
    pub look: DocumentLook,
    pub selection: Selection,
}

/// What a key did.
#[derive(Debug, PartialEq)]
pub enum Done {
    /// The caret is somewhere else, or something else is selected.
    Moved(Selection),
    Changed(Step, Selection),
    /// This text takes the place of the selection, but some of the selected lines are only in the OS.
    Beyond(String),
}

impl<'s> Editing<'s> {
    /// Places after the end of a line, or of the document, are its end.
    pub fn new(seen: &'s Seen, look: DocumentLook, selection: Selection) -> Self {
        let place = |spot: Spot| {
            let last = seen.total.saturating_sub(1);
            if spot.line > last {
                let letter = seen.line(last).map_or(0, Line::letters);
                return Spot { line: last, letter };
            }
            let most = seen.line(spot.line).map_or(spot.letter, Line::letters);
            Spot { letter: spot.letter.min(most), ..spot }
        };
        let selection = Selection { from: place(selection.from), to: place(selection.to) };
        Editing { seen, look, selection }
    }

    pub fn put(&self, text: &str) -> Done {
        self.put_at(self.selection, text)
    }

    fn put_at(&self, selection: Selection, text: &str) -> Done {
        match put(&self.seen.lines, self.seen.first, selection, text) {
            Some((step, caret)) => Done::Changed(step, Selection::caret(caret)),
            None => Done::Beyond(text.into()),
        }
    }

    /// Moves the caret. `extends` keeps the other end of the selection.
    pub fn go_to(&self, spot: Spot, extends: bool) -> Done {
        let from = if extends { self.selection.from } else { spot };
        Done::Moved(Selection { from, to: spot })
    }

    /// Deletes what is selected, or else everything up to `spot`.
    pub fn delete_to(&self, spot: Spot) -> Done {
        let selection = match self.selection.is_empty() {
            true => Selection { from: self.selection.to, to: spot },
            false => self.selection,
        };
        self.put_at(selection, "")
    }

    /// Before a line there is only its kind, such as the one of a list. Backspace takes that away first.
    pub fn delete_left(&self, by_word: bool) -> Done {
        let at = self.selection.to;
        if self.selection.is_empty()
            && at.letter == 0
            && let Some(done) = self.become_plain(at.line)
        {
            return done;
        }
        let indent = self.indent();
        let line = self.line(at.line);
        let before: String = line.chars().take(at.letter).collect();
        // One press takes back what one press of Tab gave.
        let spaces = before.len() - before.trim_end_matches(' ').len();
        if self.selection.is_empty()
            && !by_word
            && self.look == DocumentLook::Code
            && spaces == before.len()
            && spaces > 0
            && !indent.starts_with('\t')
        {
            let letter = (spaces - 1) / indent.len() * indent.len();
            return self.delete_to(Spot { letter, ..at });
        }
        self.delete_to(self.left(by_word))
    }

    /// A new line, as far in as this one. At the end of a list the list ends.
    pub fn enter(&self) -> Done {
        let at = self.selection.to;
        let text = self.line(at.line);
        if self.selection.is_empty()
            && text.is_empty()
            && let Some(done) = self.become_plain(at.line)
        {
            return done;
        }
        let (from, _) = self.selection.ends();
        let first = self.line(from.line);
        let indent: String = match self.look {
            DocumentLook::Code => {
                first.chars().take(from.letter).take_while(|ch| matches!(ch, ' ' | '\t')).collect()
            }
            DocumentLook::Page => String::new(),
        };
        self.put(&format!("\n{indent}"))
    }

    fn become_plain(&self, line: usize) -> Option<Done> {
        let old = self.seen.line(line).filter(|line| line.kind != LineKind::Plain)?;
        let new = Line { kind: LineKind::Plain, ..old.clone() };
        let step = Step::Lines { at: line, old: vec![old.clone()], new: vec![new] };
        Some(Done::Changed(step, self.selection))
    }

    /// Tab goes in with all selected lines, or up to the next column at the caret. `back` goes out.
    pub fn tab(&self, back: bool) -> Done {
        let (from, to) = self.selection.ends();
        let indent = self.indent();
        if !back && from.line == to.line {
            let before = self.line(from.line).chars().take(from.letter).count();
            let text = match indent.starts_with('\t') || self.look == DocumentLook::Page {
                true => "\t".into(),
                false => " ".repeat(indent.len() - before % indent.len()),
            };
            return self.put(&text);
        }
        // Nothing is selected in the last line when the selection ends at its start.
        let last = if to.letter == 0 && to.line > from.line { to.line - 1 } else { to.line };
        let old: Option<Vec<Line>> =
            (from.line..=last).map(|line| self.seen.line(line).cloned()).collect();
        let Some(old) = old else { return Done::Moved(self.selection) };
        let moves = |line: &Line| -> isize {
            if !back {
                return if line.text.is_empty() { 0 } else { indent.len() as isize };
            }
            let spaces = line.text.chars().take(indent.len()).take_while(|ch| *ch == ' ').count();
            -(if line.text.starts_with('\t') { 1 } else { spaces as isize })
        };
        let new = old.iter().map(|line| match moves(line) {
            0 => line.clone(),
            by if by > 0 => {
                let mut new = Line { kind: line.kind, ..Line::from(&*indent) };
                new.append(Line { kind: line.kind, ..line.clone() });
                new
            }
            by => line.split_at(by.unsigned_abs()).1,
        });
        let new: Vec<Line> = new.collect();
        if new == old {
            return Done::Moved(self.selection);
        }
        let moved = |spot: Spot| match old.get(spot.line - from.line) {
            Some(line) if spot.letter > 0 => {
                Spot { letter: spot.letter.saturating_add_signed(moves(line)), ..spot }
            }
            _ => spot,
        };
        let selection =
            Selection { from: moved(self.selection.from), to: moved(self.selection.to) };
        Done::Changed(Step::Lines { at: from.line, old, new }, selection)
    }

    /// How this file goes in: one tab, or some spaces.
    fn indent(&self) -> String {
        let lines = self.seen.lines.iter().take(LINES_TO_LEARN);
        let first = lines.map(|line| line.text.as_str()).find_map(|text| {
            let spaces = text.len() - text.trim_start_matches(' ').len();
            // One space is the edge of a comment in many languages.
            let is_indented = text.starts_with('\t') || (2..=8).contains(&spaces);
            is_indented.then(|| if spaces == 0 { "\t".into() } else { " ".repeat(spaces) })
        });
        first.unwrap_or_else(|| " ".repeat(USUAL_INDENT))
    }

    fn line(&self, index: usize) -> &str {
        self.seen.line(index).map_or("", |line| &line.text)
    }

    fn in_line(&self, spot: Spot) -> TextEdit {
        let (position, anchor) = (spot.letter, spot.letter);
        TextEdit::new(self.line(spot.line), Caret { position, anchor, scrolled_away: false })
    }

    pub fn left(&self, by_word: bool) -> Spot {
        let at = self.selection.to;
        match (at.letter, at.line) {
            (0, 0) => at,
            (0, line) => self.end_of(line - 1),
            _ => Spot { letter: self.in_line(at).left(by_word), ..at },
        }
    }

    pub fn right(&self, by_word: bool) -> Spot {
        let at = self.selection.to;
        let line = self.in_line(at);
        match at.letter < line.len() {
            true => Spot { letter: line.right(by_word), ..at },
            false if at.line + 1 < self.seen.total => Spot { line: at.line + 1, letter: 0 },
            false => at,
        }
    }

    /// Home goes to the first letter, and once more to the edge.
    pub fn home(&self) -> Spot {
        let at = self.selection.to;
        let line = self.line(at.line);
        let first = line.chars().take_while(|ch| matches!(ch, ' ' | '\t')).count();
        let letter = if at.letter == first || first == line.chars().count() { 0 } else { first };
        Spot { letter, ..at }
    }

    /// Without its lines, nobody knows how long the line is. Whoever reads the place takes the end.
    pub fn end_of(&self, line: usize) -> Spot {
        let letter = self.seen.line(line).map_or(usize::MAX, Line::letters);
        Spot { line, letter }
    }

    pub fn everything(&self) -> Selection {
        let last = self.seen.total.saturating_sub(1);
        Selection { from: Spot::default(), to: self.end_of(last) }
    }

    pub fn word_at(&self, spot: Spot) -> Selection {
        let word = self.in_line(spot).word_around(spot.letter);
        let end = |letter| Spot { letter, ..spot };
        Selection { from: end(word.start), to: end(word.end) }
    }

    /// The whole line with its line break.
    pub fn whole_line(&self, line: usize) -> Selection {
        let to = match line + 1 < self.seen.total {
            true => Spot { line: line + 1, letter: 0 },
            false => self.end_of(line),
        };
        Selection { from: Spot { line, letter: 0 }, to }
    }

    /// The text of a selection. `None` when some of its lines are only in the OS.
    pub fn text_of(&self, selection: Selection) -> Option<String> {
        selected_text(&self.seen.lines, self.seen.first, selection)
    }
}

#[cfg(test)]
mod tests {
    use os_core::document::{lines_of, text_of};

    use super::*;

    fn seen(text: &str) -> Seen {
        let lines = lines_of(text);
        Seen { total: lines.len(), lines, ..Seen::default() }
    }

    /// `|` is the caret, and `[` the other end of the selection.
    fn after(marked: &str, key: impl Fn(&Editing) -> Done) -> String {
        let place = |sign: char, other: char| {
            let before = marked.split_once(sign)?.0.replace(other, "");
            let line = before.matches('\n').count();
            Some(Spot { line, letter: before.rsplit('\n').next()?.chars().count() })
        };
        let to = place('|', '[').unwrap();
        let selection = Selection { from: place('[', '|').unwrap_or(to), to };
        let mut seen = seen(&marked.replace(['[', '|'], ""));
        let done = key(&Editing::new(&seen.clone(), DocumentLook::Code, selection));
        let selection = match done {
            Done::Moved(selection) => selection,
            Done::Changed(step, selection) => {
                assert!(seen.apply(&step));
                selection
            }
            Done::Beyond(text) => panic!("{text}"),
        };
        let mut lines: Vec<Vec<char>> =
            seen.lines.iter().map(|line| line.text.chars().collect()).collect();
        let mut signs = vec![(selection.to, '|')];
        if !selection.is_empty() {
            signs.push((selection.from, '['));
        }
        signs.sort_by_key(|(spot, _)| std::cmp::Reverse(*spot));
        for (spot, sign) in signs {
            lines[spot.line].insert(spot.letter, sign);
        }
        let lines: Vec<String> = lines.into_iter().map(|line| line.into_iter().collect()).collect();
        lines.join("\n")
    }

    #[test]
    fn enter_goes_in_as_far_as_the_line() {
        assert_eq!(after("  let a;|", |it| it.enter()), "  let a;\n  |");
        assert_eq!(after("\ta|b", |it| it.enter()), "\ta\n\t|b");
        assert_eq!(after(" | a", |it| it.enter()), " \n | a");
        assert_eq!(after("a[b\nc|d", |it| it.enter()), "a\n|d");
    }

    #[test]
    fn tab_goes_in_and_out_like_the_rest_of_the_file() {
        assert_eq!(after("|a", |it| it.tab(false)), "    |a");
        assert_eq!(after("a|", |it| it.tab(false)), "a   |");
        assert_eq!(after("\tx\n|a", |it| it.tab(false)), "\tx\n\t|a");
        assert_eq!(after("  x\n[a\nb|\nc", |it| it.tab(false)), "  x\n[  a\n  b|\nc");
        assert_eq!(after("  x\n[  a\n b\n|c", |it| it.tab(true)), "  x\n[a\nb\n|c");
        assert_eq!(after("  x|", |it| it.tab(true)), "x|");
        assert_eq!(after("x|", |it| it.tab(true)), "x|");
    }

    #[test]
    fn backspace_joins_lines_and_takes_back_a_tab() {
        assert_eq!(after("a\n|b", |it| it.delete_left(false)), "a|b");
        assert_eq!(after("    b\n       |b", |it| it.delete_left(false)), "    b\n    |b");
        assert_eq!(after("one two|", |it| it.delete_left(true)), "one |");
        assert_eq!(after("[one\ntw|o", |it| it.delete_left(false)), "|o");
        assert_eq!(after("|", |it| it.delete_left(false)), "|");
        assert_eq!(after("a|\nb", |it| it.delete_to(it.right(false))), "a|b");
    }

    #[test]
    fn a_list_ends_with_an_empty_entry() {
        let mut seen = seen("");
        seen.lines[0].kind = LineKind::Bullet;
        for key in [|it: &Editing| it.enter(), |it: &Editing| it.delete_left(false)] {
            let it = Editing::new(&seen, DocumentLook::Page, Selection::default());
            let Done::Changed(Step::Lines { new, .. }, _) = key(&it) else { panic!() };
            assert_eq!(new, [Line::default()]);
        }
    }

    #[test]
    fn home_goes_to_the_first_letter_and_then_to_the_edge() {
        let home = |it: &Editing| it.go_to(it.home(), false);
        assert_eq!(after("  ab|", home), "  |ab");
        assert_eq!(after("  |ab", home), "|  ab");
        assert_eq!(after("ab|", |it| it.go_to(it.home(), true)), "|ab[");
    }

    #[test]
    fn a_selection_can_go_beyond_the_lines_that_are_here() {
        let mut seen = seen("a\nb");
        (seen.first, seen.total) = (5, 100);
        let it = Editing::new(&seen, DocumentLook::Code, Selection::default());
        let all = Editing { selection: it.everything(), ..it };
        assert_eq!(all.selection.to.line, 99);
        assert_eq!(all.put("x"), Done::Beyond("x".into()));
        assert_eq!(all.text_of(all.selection), None);
        assert_eq!(all.text_of(all.whole_line(5)).unwrap(), "a\n");
    }

    #[test]
    fn words_are_selected_in_their_line() {
        let seen = seen("fn main() {\n}");
        let it = Editing::new(&seen, DocumentLook::Code, Selection::default());
        assert_eq!(it.text_of(it.word_at(Spot { line: 0, letter: 5 })).unwrap(), "main");
        assert_eq!(text_of(&seen.lines[..1]), "fn main() {");
    }
}
