//! Styles in a file whose lines say themselves what they look like, such as a Word file. There are no signs in the
//! text, so nothing of it moves.

use super::lists::{InList, MOST_LEVELS};
use super::signs::in_word;
use super::style::{Page, Part};
use super::{Align, Line, LineKind, Mark, MarkLook, Selection};

impl Line {
    /// Looks that somebody chose at a place before writing there. They are marks without letters. Where the letters
    /// have such a look already, it means that the next ones don't.
    pub(super) fn waiting_at(&self, letter: usize) -> impl Iterator<Item = Mark> {
        self.marks.iter().filter(move |mark| mark.from == mark.to && mark.from == letter).copied()
    }

    /// After somebody wrote at the end, which was at `end`: the new letters look like the one before them, or
    /// as somebody has just chosen.
    pub(super) fn go_on_with_marks(&mut self, end: usize) {
        let new_end = self.letters();
        if new_end == end {
            return;
        }
        let waiting: Vec<Mark> = self.waiting_at(end).collect();
        self.marks.retain(|mark| mark.from < mark.to);
        let is_waiting = |look| waiting.iter().any(|it| it.look == look);
        let mut goes_on = Vec::new();
        for mark in self.marks.iter_mut().filter(|mark| mark.to == end && mark.look.is_style()) {
            goes_on.push(mark.look);
            if !is_waiting(mark.look) {
                mark.to = new_end;
            }
        }
        let new = waiting.iter().filter(|it| !goes_on.contains(&it.look));
        self.marks.extend(new.map(|it| Mark { from: end, to: new_end, look: it.look }));
    }

    /// Whether all letters between two places have a look, or without any, whether the next one there gets it.
    fn has_look(&self, from: usize, to: usize, look: MarkLook) -> bool {
        let mut marks = self.marks.iter().filter(|mark| mark.look == look && mark.from < mark.to);
        if from == to {
            let goes_on = marks.any(|mark| mark.from < from && from <= mark.to);
            return goes_on != self.waiting_at(from).any(|mark| mark.look == look);
        }
        let letters = self.text.chars().enumerate().take(to).skip(from);
        let mut letters = letters.filter(|(_, letter)| !letter.is_whitespace()).peekable();
        letters.peek().is_some()
            && letters.all(|(at, _)| marks.clone().any(|mark| (mark.from..mark.to).contains(&at)))
    }

    fn set_look(&mut self, from: usize, to: usize, look: MarkLook, on: bool) {
        let mut marks = Vec::new();
        let (mut start, mut end) = (from, to);
        for mark in self.marks.drain(..).filter(|mark| mark.from < mark.to) {
            if mark.look != look || mark.to < from || mark.from > to {
                marks.push(mark);
            } else if on {
                (start, end) = (start.min(mark.from), end.max(mark.to));
            } else {
                let parts = [(mark.from, mark.to.min(from)), (mark.from.max(to), mark.to)];
                let parts = parts.into_iter().filter(|(from, to)| from < to);
                marks.extend(parts.map(|(from, to)| Mark { from, to, look }));
            }
        }
        if on {
            marks.push(Mark { from: start, to: end, look });
        }
        marks.sort_by_key(|mark| (mark.from, mark.to));
        self.marks = marks;
    }

    /// Another kind, with the list that goes with it.
    pub fn become_kind(&mut self, kind: LineKind) {
        if self.kind == kind {
            return;
        }
        let level = if is_list(self.kind) && is_list(kind) { self.list.level } else { 0 };
        (self.kind, self.list) = (kind, InList { level, ..InList::default() });
    }

    /// The same line of a list one level further in or out. `None` when there is no such level.
    pub fn at_level(&self, back: bool) -> Option<Line> {
        let level = match back {
            true => self.list.level.checked_sub(1)?,
            false => Some(self.list.level + 1).filter(|it| usize::from(*it) < MOST_LEVELS)?,
        };
        // How the number of another level is written, only the file knows.
        let list = InList { id: self.list.id, level, ..InList::default() };
        is_list(self.kind).then(|| Line { list, ..self.clone() })
    }
}

fn is_list(kind: LineKind) -> bool {
    matches!(kind, LineKind::Bullet | LineKind::Numbered)
}

impl Page<'_> {
    pub(super) fn style_rich_words(
        &self,
        selection: Selection,
        look: MarkLook,
        parts: &[Part],
        new: &mut [Line],
    ) {
        if let (true, [(_, line, _, letter, _)], [new]) = (selection.is_empty(), parts, &mut *new) {
            if let Some((from, to)) = in_word(&line.text, *letter) {
                return new.set_look(from, to, look, !line.has_look(from, to, look));
            }
            let is_it = |mark: &Mark| mark.from == mark.to && mark.look == look;
            let was_waiting = line.waiting_at(*letter).any(|mark| is_it(&mark));
            new.marks.retain(|mark| !is_it(mark));
            if !was_waiting {
                new.marks.push(Mark { from: *letter, to: *letter, look });
            }
            return;
        }
        let has_text = |line: &Line, from, to| {
            line.text.chars().take(to).skip(from).any(|letter| !letter.is_whitespace())
        };
        let mut texts = parts.iter().filter(|(_, line, _, from, to)| has_text(line, *from, *to));
        let on = !texts.all(|(_, line, _, from, to)| line.has_look(*from, *to, look));
        for ((.., from, to), new) in parts.iter().zip(new) {
            if from < to {
                new.set_look(*from, *to, look, on);
            }
        }
    }

    pub(super) fn style_rich_lines(kind: LineKind, new: &mut [Line]) {
        let several = new.len() > 1;
        // Rows stay rows, and empty lines between paragraphs stay empty.
        let counts = |line: &&mut Line| {
            line.kind != LineKind::Row && !(several && line.text.trim().is_empty())
        };
        let mut all = new.iter_mut().filter(counts);
        let kind = if all.all(|line| line.kind == kind) { LineKind::Plain } else { kind };
        new.iter_mut().filter(counts).for_each(|line| line.become_kind(kind));
    }

    pub(super) fn align_lines(align: Align, new: &mut [Line]) {
        // The file keeps the side of each paragraph in a cell for itself.
        new.iter_mut().filter(|it| it.kind != LineKind::Row).for_each(|it| it.align = align);
    }

    /// The looks that all of the selected words have.
    pub(super) fn rich_looks(&self, selection: Selection, parts: &[Part]) -> Vec<MarkLook> {
        let looks = [
            MarkLook::Bold,
            MarkLook::Italic,
            MarkLook::Underlined,
            MarkLook::Struck,
            MarkLook::Code,
        ];
        let is_on = |look: &MarkLook| {
            let mut texts = parts.iter().filter(|(.., from, to)| selection.is_empty() || from < to);
            let has = |(_, line, _, from, to): &Part| line.has_look(*from, *to, *look);
            texts.clone().next().is_some() && texts.all(has)
        };
        looks.into_iter().filter(is_on).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Spot, Step, Style, put};
    use super::*;

    fn page(line: &Line) -> Page<'_> {
        Page { lines: std::slice::from_ref(line), kinds: &[], first: 0 }
    }

    fn at(from: usize, to: usize) -> Selection {
        let spot = |letter| Spot { line: 0, letter };
        Selection { from: spot(from), to: spot(to) }
    }

    fn styled(line: &Line, selection: Selection, style: Style) -> Line {
        match page(line).style(selection, &style).unwrap().0 {
            Some(Step::Lines { new, .. }) => new[0].clone(),
            None => line.clone(),
        }
    }

    fn bold() -> Style {
        Style { look: Some(MarkLook::Bold), ..Style::default() }
    }

    fn marks(line: &Line) -> Vec<(usize, usize)> {
        line.marks.iter().map(|mark| (mark.from, mark.to)).collect()
    }

    fn typed(line: &Line, letter: usize, text: &str) -> Line {
        let lines = std::slice::from_ref(line);
        let (Step::Lines { new, .. }, _) = put(lines, 0, at(letter, letter), text).unwrap();
        new[0].clone()
    }

    #[test]
    fn a_look_grows_and_shrinks() {
        let line = styled(&"one two three".into(), at(4, 7), bold());
        assert_eq!(marks(&line), [(4, 7)]);
        let line = styled(&line, at(0, 5), bold());
        assert_eq!(marks(&line), [(0, 7)], "not all of it was bold");
        assert_eq!(marks(&styled(&line, at(4, 5), bold())), [(0, 4), (5, 7)]);
        assert_eq!(marks(&styled(&line, at(10, 10), bold())), [(0, 7), (8, 13)], "a whole word");
    }

    #[test]
    fn a_look_that_is_chosen_first_counts_for_the_next_letters() {
        let on = styled(&"a ".into(), at(2, 2), bold());
        assert_eq!(page(&on).style_here(at(2, 2)).looks, [MarkLook::Bold]);
        assert_eq!(marks(&styled(&on, at(2, 2), bold())), [], "and it can be taken back");
        let line = typed(&typed(&on, 2, "b"), 3, "c");
        assert_eq!((line.text.as_str(), marks(&line)), ("a bc", vec![(2, 4)]));
        let off = styled(&line, at(4, 4), bold());
        assert_eq!(page(&off).style_here(at(4, 4)).looks, []);
        let line = typed(&typed(&off, 4, " "), 5, "d");
        assert_eq!((line.text.as_str(), marks(&line)), ("a bc d", vec![(2, 4)]));
        assert_eq!(marks(&typed(&off, 0, "x")), [(3, 5)], "somewhere else it is forgotten");
    }

    #[test]
    fn a_line_changes_its_kind_and_its_side() {
        let style = |kind| Style { kind: Some(kind), ..Style::default() };
        let item = styled(&"a".into(), at(0, 0), style(LineKind::Bullet)).at_level(false).unwrap();
        let item = styled(&item, at(0, 0), style(LineKind::Numbered));
        assert_eq!((item.kind, item.list.level), (LineKind::Numbered, 1));
        let plain = styled(&item, at(0, 0), style(LineKind::Numbered));
        assert_eq!(plain, Line::from("a"));
        let center = Style { align: Some(Align::Center), ..Style::default() };
        let line = styled(&plain, at(0, 0), center);
        assert_eq!(page(&line).style_here(at(0, 0)).align, Some(Align::Center));
    }
}
