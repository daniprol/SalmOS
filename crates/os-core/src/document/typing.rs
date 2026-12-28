//! What a key does to the lines of a document. The screen uses it to show a letter at once, and the OS when
//! only it has all lines that are selected.

use super::comments::{comments_between, one_place_each};
use super::lists::numbers_of;
use super::results::{ShownCell, follow, shown_in};
use super::{
    Line, LineKind, Mark, Rows, Seen, Selection, Spot, Step, rows, selected_lines, text_of,
};
use crate::typing::Edit;

impl Line {
    /// How many letters it has.
    pub fn letters(&self) -> usize {
        self.text.chars().count()
    }

    /// Its two parts, before and after a place. Both are of its kind, in its list, and keep their marks and comments. The first one is
    /// still the same line for its file, unless nothing is in it.
    pub fn split_at(&self, letter: usize) -> (Line, Line) {
        let byte = self.text.char_indices().nth(letter).map_or(self.text.len(), |(at, _)| at);
        let (before, after) = self.text.split_at(byte);
        let part = |text: &str, from, to, origin| Line {
            text: text.into(),
            kind: self.kind,
            marks: marks_between(&self.marks, from, to),
            comments: comments_between(&self.comments, from, to),
            list: self.list.clone(),
            align: self.align,
            origin,
            ..Line::default()
        };
        let (first, second) = if letter == 0 { (None, self.origin) } else { (self.origin, None) };
        (part(before, 0, letter, first), part(after, letter, usize::MAX, second))
    }

    /// Puts another line behind this one. A mark that goes on there stays one mark.
    pub fn append(&mut self, other: Line) {
        let end = self.letters();
        for mark in other.marks {
            let mark = Mark { from: mark.from + end, to: mark.to + end, ..mark };
            let before =
                self.marks.iter_mut().find(|it| it.look == mark.look && it.to == mark.from);
            match before {
                Some(before) => before.to = mark.to,
                None => self.marks.push(mark),
            }
        }
        self.join_comments(other.comments, end);
        self.text.push_str(&other.text);
        self.origin = self.origin.or(other.origin);
    }

    /// Writes at the end, in the style of the last letter.
    pub(super) fn write(&mut self, text: &str) {
        let end = self.letters();
        self.text.push_str(text);
        self.go_on_with_marks(end);
    }
}

/// The parts of marks that are between the letters `from` and `to`, counted from `from`. Marks that have no letter
/// there are left out.
fn marks_between(marks: &[Mark], from: usize, to: usize) -> Vec<Mark> {
    let mut between = Vec::new();
    for mark in marks {
        let (start, end) = (mark.from.max(from).min(to), mark.to.max(from).min(to));
        if start < end {
            between.push(Mark { from: start - from, to: end - from, ..*mark });
        }
    }
    between
}

/// The step that puts `text` in the place of what is selected, and where the caret is afterwards. `lines` are
/// those from the line `first` on. `None` when they don't have all of the selection.
pub fn put(lines: &[Line], first: usize, selection: Selection, text: &str) -> Option<(Step, Spot)> {
    let (from, to) = selection.ends();
    let old = lines.get(from.line.checked_sub(first)?..=to.line.checked_sub(first)?)?;
    if old.first()?.kind == LineKind::Row || old.last()?.kind == LineKind::Row {
        return rows::put(old, selection, text);
    }
    let (mut start, _) = old.first()?.split_at(from.letter);
    if from == to {
        start.marks.extend(old.first()?.waiting_at(from.letter));
    }
    let (_, rest) = old.last()?.split_at(to.letter);
    if start.text.is_empty() && old.len() > 1 {
        (start.kind, start.align) = (rest.kind, rest.align);
        start.list.clone_from(&rest.list);
    }
    // After the title of a page, people write its text.
    let next = match start.kind {
        LineKind::Heading(_) if rest.text.is_empty() => Line::default(),
        kind => Line { kind, list: start.list.clone(), align: start.align, ..Line::default() },
    };
    let mut new = vec![start];
    for (index, part) in text.split('\n').enumerate() {
        if index > 0 {
            new.push(next.clone());
        }
        if let Some(last) = new.last_mut() {
            last.write(part);
        }
    }
    let line = from.line + new.len() - 1;
    let last = new.last_mut()?;
    let caret = Spot { line, letter: last.letters() };
    last.append(rest);
    one_place_each(&mut new);
    // Whoever writes something else in a line still has the same line.
    if new.iter().all(|line| line.origin.is_none()) {
        let origin = old.iter().find_map(|line| line.origin);
        new.first_mut()?.origin = origin;
    }
    Some((Step::Lines { at: from.line, old: old.to_vec(), new }, caret))
}

/// The text of a selection, with the same `lines` and `first` as for [`put`].
pub fn selected_text(lines: &[Line], first: usize, selection: Selection) -> Option<String> {
    selected_lines(lines, first, selection).map(|lines| text_of(&lines))
}

impl Seen {
    /// The rows of a table that are here.
    pub fn rows(&self) -> Option<Rows<'_>> {
        let separator = self.table.as_ref()?.separator;
        Some(Rows { lines: &self.lines, first: self.first, total: self.total, separator })
    }

    pub fn line(&self, index: usize) -> Option<&Line> {
        self.lines.get(index.checked_sub(self.first)?)
    }

    /// What a cell in one of these lines shows, when it isn't what it says.
    pub fn result(&self, line: usize, column: usize) -> Option<&ShownCell> {
        shown_in(self.results.get(line.checked_sub(self.first)?)?, column)
    }

    /// What a line is on a page.
    pub fn kind(&self, index: usize) -> LineKind {
        let read = index.checked_sub(self.first).and_then(|at| self.kinds.get(at)).copied();
        read.or_else(|| Some(self.line(index)?.kind)).unwrap_or_default()
    }

    /// The number of a line in its list, or nothing.
    pub fn number(&self, index: usize) -> &str {
        let number = index.checked_sub(self.first).and_then(|at| self.numbers.get(at));
        number.map_or("", String::as_str)
    }

    /// Whether these lines are here at this place.
    pub fn has(&self, at: usize, lines: &[Line]) -> bool {
        let start = at.checked_sub(self.first);
        start.and_then(|start| self.lines.get(start..start + lines.len())) == Some(lines)
    }

    /// Shows a step before the OS has done it. Letters keep their colors until it knows the new ones. Returns
    /// whether the old lines were here.
    pub fn apply(&mut self, step: &Step) -> bool {
        let Step::Lines { at, old, new } = step;
        if !self.has(*at, old) {
            return false;
        }
        let range = at - self.first..at - self.first + old.len();
        if self.colors.len() == self.lines.len() {
            let before: Vec<_> = self.colors[range.clone()].iter().zip(old).collect();
            let colors = new.iter().enumerate().map(|(index, line)| {
                let same = before.get(index);
                same.map_or(Vec::new(), |(colors, old)| moved(colors, &old.text, &line.text))
            });
            let colors: Vec<_> = colors.collect();
            self.colors.splice(range.clone(), colors);
        }
        if self.kinds.len() == self.lines.len() {
            let before = self.kinds[range.clone()].to_vec();
            let kinds = (0..new.len()).map(|at| before.get(at).copied().unwrap_or_default());
            self.kinds.splice(range.clone(), kinds);
        }
        if self.numbers.len() == self.lines.len() {
            // The OS counts them again.
            self.numbers.splice(range.clone(), vec![String::new(); new.len()]);
        }
        if let Some(table) = self.table.as_ref().filter(|_| !self.results.is_empty()) {
            follow(&mut self.results, range.start, old, new, table.separator);
        }
        for change in self.changes.iter_mut().filter(|it| it.at >= at + old.len().max(1)) {
            change.at = change.at - old.len() + new.len();
        }
        self.lines.splice(range, new.iter().cloned());
        self.total = self.total + new.len() - old.len();
        if self.is_rich && self.first == 0 {
            self.numbers = numbers_of(&self.lines);
        }
        true
    }
}

/// The colors and the looks of a line after somebody typed in it.
pub(super) fn moved(colors: &[Mark], old: &str, new: &str) -> Vec<Mark> {
    let edit = Edit::between(old, new);
    let end = new.chars().count();
    let added = edit.added.len();
    let is_new = |at: usize| edit.removed == 0 && at == edit.at;
    // What is added at the end of a word gets its color, because most often the word goes on.
    let place = |at| if is_new(at) { at + added } else { edit.moved_caret(at) };
    let marks = colors.iter().map(|mark| Mark {
        from: place(mark.from).min(end),
        to: place(mark.to).min(end),
        ..*mark
    });
    marks.filter(|mark| mark.from < mark.to).collect()
}

#[cfg(test)]
mod tests {
    use super::super::{MarkLook, lines_of};
    use super::*;

    fn select(from: (usize, usize), to: (usize, usize)) -> Selection {
        let spot = |(line, letter)| Spot { line, letter };
        Selection { from: spot(from), to: spot(to) }
    }

    fn typed(text: &str, selection: Selection, new: &str) -> (String, (usize, usize)) {
        let mut lines = lines_of(text);
        let (step, caret) = put(&lines, 0, selection, new).unwrap();
        step.apply(&mut lines).unwrap();
        (text_of(&lines), (caret.line, caret.letter))
    }

    #[test]
    fn text_takes_the_place_of_what_is_selected() {
        assert_eq!(typed("niño", select((0, 3), (0, 3)), "x"), ("niñxo".into(), (0, 4)));
        assert_eq!(typed("one\ntwo", select((1, 1), (0, 1)), ""), ("owo".into(), (0, 1)));
        assert_eq!(typed("ab", select((0, 1), (0, 1)), "1\n\n2"), ("a1\n\n2b".into(), (2, 1)));
        assert_eq!(typed("ab\nc", select((0, 0), (1, 99)), ""), ("".into(), (0, 0)));
        assert_eq!(put(&lines_of("a"), 5, select((4, 0), (5, 0)), ""), None);
    }

    #[test]
    fn styles_go_on_and_stay_at_their_letters() {
        let bold = |from, to| Mark { from, to, look: MarkLook::Bold };
        let line = Line { marks: vec![bold(2, 5)], ..Line::from("a bold b") };
        let at = |from, to| select((0, from), (0, to));
        let marks = |selection, text| {
            let (Step::Lines { new, .. }, _) =
                put(std::slice::from_ref(&line), 0, selection, text).unwrap();
            new.into_iter().map(|line| line.marks).collect::<Vec<_>>()
        };
        assert_eq!(marks(at(3, 3), "xy"), [vec![bold(2, 7)]]);
        assert_eq!(marks(at(5, 5), "x"), [vec![bold(2, 6)]]);
        assert_eq!(marks(at(0, 1), ""), [vec![bold(1, 4)]]);
        assert_eq!(marks(at(3, 3), "\n"), [vec![bold(2, 3)], vec![bold(0, 2)]]);
    }

    #[test]
    fn a_new_line_after_a_title_is_plain() {
        let title = Line { kind: LineKind::Heading(1), ..Line::from("Title") };
        let kinds = |letter| {
            let (Step::Lines { new, .. }, _) =
                put(std::slice::from_ref(&title), 0, select((0, letter), (0, letter)), "\n")
                    .unwrap();
            [new[0].kind, new[1].kind]
        };
        assert_eq!(kinds(5), [LineKind::Heading(1), LineKind::Plain]);
        assert_eq!(kinds(2), [LineKind::Heading(1), LineKind::Heading(1)]);
    }

    #[test]
    fn a_step_shows_before_the_os_has_done_it() {
        let word = |from, to| vec![Mark { from, to, look: MarkLook::Keyword }];
        let mut seen = Seen {
            first: 10,
            lines: lines_of("let a\nfn b"),
            colors: vec![word(0, 3), word(0, 2)],
            total: 50,
            ..Seen::default()
        };
        let (step, _) = put(&seen.lines, 10, select((10, 0), (10, 0)), "x\n").unwrap();
        assert!(seen.apply(&step));
        assert_eq!((text_of(&seen.lines).as_str(), seen.total), ("x\nlet a\nfn b", 51));
        assert_eq!((seen.colors.len(), &seen.colors[2]), (3, &word(0, 2)));
        assert!(!seen.apply(&step));
        let (step, _) = put(&seen.lines, 10, select((12, 0), (12, 0)), "  ").unwrap();
        assert!(seen.apply(&step));
        assert_eq!(seen.colors[2], word(2, 4));
    }
}
