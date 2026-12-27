//! What some keys do on a page whose file says itself what its lines look like, such as a Word file: tables, levels of
//! lists, and pasting with looks.

use os_core::document::cells::{BREAK, CELL};
use os_core::document::{insert, selected_lines, table_in};
use os_core::{Line, LineKind, MarkLook, Selection, Spot, Step};

use super::editing::{Done, Editing};
use super::typeable;
use crate::ui::events::{Controller, Key, Mods};

/// Lines that were copied last, with their looks.
pub struct CopiedLines {
    /// Their text, which is on the clipboard.
    text: String,
    lines: Vec<Line>,
    /// The file that they are from. Its pictures are only there.
    path: String,
}

impl Editing<'_> {
    /// `None` for keys that do the same as on every page.
    pub fn rich_key(&self, key: Key, mods: Mods) -> Option<Done> {
        if !self.seen.is_rich {
            return None;
        }
        let at = self.selection.to;
        let line = self.seen.line(at.line)?;
        let is_row = line.kind == LineKind::Row;
        let is_caret = self.selection.is_empty();
        match key {
            Key::Char('b') if mods.ctrl => Some(self.style(MarkLook::Bold)),
            Key::Char('i') if mods.ctrl => Some(self.style(MarkLook::Italic)),
            Key::Char('u') if mods.ctrl => Some(self.style(MarkLook::Underlined)),
            Key::Enter if mods.shift => Some(self.put(&BREAK.to_string())),
            Key::Enter if is_caret && !is_row && line.text.is_empty() => {
                Some(self.instead(line, line.at_level(true).or_else(|| plain(line))?))
            }
            Key::Backspace if is_caret && !is_row && at.letter == 0 => {
                Some(self.instead(line, plain(line)?))
            }
            Key::Backspace | Key::Delete => self.delete_rows(),
            Key::Tab if is_row => Some(self.next_cell(line, mods.shift)),
            Key::Tab if self.selection.from.line == at.line => {
                Some(self.instead(line, line.at_level(mods.shift)?))
            }
            Key::Home if is_row => {
                let letter = line.cell_at(at.letter).0;
                Some(self.go_to(Spot { letter, ..at }, mods.shift))
            }
            Key::End if is_row => {
                let letter = line.cell_at(at.letter).1;
                Some(self.go_to(Spot { letter, ..at }, mods.shift))
            }
            _ => None,
        }
    }

    fn instead(&self, old: &Line, new: Line) -> Done {
        let at = self.selection.to.line;
        let step = Step::Lines { at, old: vec![old.clone()], new: vec![new] };
        Done::Changed(step, self.selection)
    }

    /// Tab selects what is in the next cell. After the last one of a table comes a new row.
    fn next_cell(&self, line: &Line, back: bool) -> Done {
        let at = self.selection.to;
        let (start, end) = line.cell_at(at.letter);
        let row = |at: usize| self.seen.line(at).filter(|line| line.kind == LineKind::Row);
        let cell = |line: usize, row: &Line, letter: usize| {
            let (from, to) = row.cell_at(letter);
            let spot = |letter| Spot { line, letter };
            Done::Moved(Selection { from: spot(from), to: spot(to) })
        };
        let above = || at.line.checked_sub(1).and_then(|at| Some((at, row(at)?)));
        match back {
            true if start > 0 => cell(at.line, line, start - 1),
            true => above().map_or(Done::Moved(self.selection), |(above, row)| {
                cell(above, row, row.letters())
            }),
            false if end < line.letters() => cell(at.line, line, end + 1),
            false => match row(at.line + 1) {
                Some(below) => cell(at.line + 1, below, 0),
                None => {
                    let below = at.line + 1;
                    let step = Step::Lines { at: below, old: vec![], new: vec![line.empty_row()] };
                    Done::Changed(step, Selection::caret(Spot { line: below, letter: 0 }))
                }
            },
        }
    }

    /// Whole rows go away. With only some of their letters selected, the cells become empty.
    fn delete_rows(&self) -> Option<Done> {
        let (from, to) = self.selection.ends();
        let lines: Option<Vec<Line>> =
            (from.line..=to.line).map(|at| self.seen.line(at).cloned()).collect();
        let old = lines.filter(|lines| lines.iter().all(|line| line.kind == LineKind::Row))?;
        if self.selection.is_empty() || from.letter > 0 || to.letter < old.last()?.letters() {
            return None;
        }
        // A cell alone in its row can be meant too.
        if old.len() == 1 && !old[0].text.contains(CELL) {
            return None;
        }
        let new = if old.len() == self.seen.total { vec![Line::default()] } else { Vec::new() };
        let line = from.line.min((self.seen.total - old.len()).saturating_sub(1));
        let caret = Selection::caret(Spot { line, letter: 0 });
        Some(Done::Changed(Step::Lines { at: from.line, old, new }, caret))
    }

    fn paste(&self, new: Vec<Line>) -> Option<Done> {
        let (step, caret) = insert(&self.seen.lines, self.seen.first, self.selection, new)?;
        Some(Done::Changed(step, Selection::caret(caret)))
    }
}

/// The same line without its kind. `None` when it has none.
fn plain(line: &Line) -> Option<Line> {
    let mut plain = line.clone();
    plain.become_kind(LineKind::Plain);
    (line.kind != LineKind::Plain).then_some(plain)
}

impl Controller {
    /// Keeps the lines beside their text, which is all that the clipboard has. Returns that text.
    pub(super) fn copy_lines(
        &mut self,
        it: &Editing,
        what: Selection,
        path: &str,
    ) -> Option<String> {
        if !it.seen.is_rich {
            return None;
        }
        let lines = selected_lines(&it.seen.lines, it.seen.first, what)?;
        let text = lines.iter().map(Line::copied).collect::<Vec<_>>().join("\n");
        self.copied_lines = Some(CopiedLines { text: text.clone(), lines, path: path.into() });
        Some(text)
    }

    /// Ctrl+V: lines with their looks, or a table of cells that were copied somewhere else. `None` for a plain text.
    pub(super) fn paste_lines(&self, it: &Editing, path: &str) -> Option<Done> {
        if !it.seen.is_rich {
            return None;
        }
        let text = typeable(&self.clipboard);
        let Some(copied) = self.copied_lines.as_ref().filter(|it| typeable(&it.text) == text)
        else {
            return it.paste(table_in(&text)?);
        };
        let mut lines = copied.lines.clone();
        if copied.path != path {
            lines.iter_mut().for_each(Line::forget_file);
        }
        it.paste(lines)
    }
}

#[cfg(test)]
mod tests {
    use os_core::document::text_of;
    use os_core::{Align, DocumentLook, Seen};

    use super::*;

    fn row(text: &str) -> Line {
        Line { kind: LineKind::Row, ..Line::from(&*text.replace('|', "\u{1f}")) }
    }

    /// The text after a key, with `|` between cells, and what is selected.
    fn after(lines: &[Line], from: (usize, usize), to: (usize, usize), key: Key) -> String {
        let spot = |(line, letter)| Spot { line, letter };
        let selection = Selection { from: spot(from), to: spot(to) };
        let mut lines = lines.to_vec();
        let total = lines.len();
        let seen = Seen { lines: lines.clone(), total, is_rich: true, ..Seen::default() };
        let it = Editing::new(&seen, DocumentLook::Page, selection);
        let selection = match it.rich_key(key, Mods::default()) {
            None => return "nothing".into(),
            Some(Done::Changed(step, selection)) => {
                step.apply(&mut lines).unwrap();
                selection
            }
            Some(Done::Moved(selection)) => selection,
            Some(Done::Beyond(_)) => panic!("all lines are here"),
        };
        let Selection { from, to } = selection;
        let text = text_of(&lines).replace(CELL, "|");
        format!("{text} {}:{} {}:{}", from.line, from.letter, to.line, to.letter)
    }

    #[test]
    fn tab_goes_through_the_cells_and_adds_a_row() {
        let lines = [row("ab|c"), row("d|e")];
        assert_eq!(after(&lines, (0, 1), (0, 1), Key::Tab), "ab|c\nd|e 0:3 0:4");
        assert_eq!(after(&lines, (0, 3), (0, 3), Key::Tab), "ab|c\nd|e 1:0 1:1");
        assert_eq!(after(&lines, (1, 2), (1, 2), Key::Tab), "ab|c\nd|e\n| 2:0 2:0");
    }

    #[test]
    fn whole_rows_go_away() {
        let lines = ["a".into(), row("b|c"), row("d|e"), "f".into()];
        assert_eq!(after(&lines, (1, 0), (2, 3), Key::Delete), "a\nf 1:0 1:0");
        assert_eq!(after(&lines, (1, 1), (2, 3), Key::Delete), "nothing");
        assert_eq!(after(&lines[1..3], (0, 0), (1, 3), Key::Backspace), " 0:0 0:0");
    }

    #[test]
    fn a_list_goes_out_level_by_level_and_ends() {
        let item = |level: u8| {
            let mut line = Line { align: Align::Center, ..Line::default() };
            line.become_kind(LineKind::Bullet);
            (0..level).for_each(|_| line = line.at_level(false).unwrap());
            line
        };
        let pressed = |line: &Line, key: Key| {
            let lines = vec![line.clone()];
            let seen = Seen { lines, total: 1, is_rich: true, ..Seen::default() };
            let it = Editing::new(&seen, DocumentLook::Page, Selection::default());
            match it.rich_key(key, Mods::default()) {
                Some(Done::Changed(Step::Lines { new, .. }, _)) => new[0].clone(),
                other => panic!("{other:?}"),
            }
        };
        assert_eq!(pressed(&item(1), Key::Enter), item(0));
        let plain = Line { align: Align::Center, ..Line::default() };
        assert_eq!(pressed(&item(0), Key::Enter), plain);
        assert_eq!(pressed(&item(1), Key::Backspace), plain);
        assert_eq!(pressed(&item(0), Key::Tab), item(1));
    }
}
