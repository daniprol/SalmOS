//! Copying and pasting whole lines with the looks of their words, in a file that says those itself.

use super::comments::one_place_each;
use super::{Line, LineKind, Selection, Spot, Step, put};

/// What is selected, with the looks of the words. They are new lines, wherever they go. `lines` are those from the line
/// `first` on. `None` when they don't have all of the selection.
pub fn selected_lines(lines: &[Line], first: usize, selection: Selection) -> Option<Vec<Line>> {
    let (from, to) = selection.ends();
    let lines = lines.get(from.line.checked_sub(first)?..=to.line.checked_sub(first)?)?;
    let mut lines = lines.to_vec();
    let last = lines.last_mut()?;
    *last = last.split_at(to.letter).0;
    let start = lines.first_mut()?;
    *start = start.split_at(from.letter).1;
    lines.iter_mut().for_each(|line| line.origin = None);
    Some(lines)
}

/// The step that puts lines with looks in the place of what is selected, like [`put`]. Rows become a table, and in a
/// cell everything is a text.
pub fn insert(
    lines: &[Line],
    first: usize,
    selection: Selection,
    mut new: Vec<Line>,
) -> Option<(Step, Spot)> {
    let (Step::Lines { at, old, new: mut all }, caret) = put(lines, first, selection, "")?;
    let place = caret.line - at;
    if all[place].kind == LineKind::Row {
        let text = new.iter().map(Line::copied).collect::<Vec<_>>().join("\n");
        return put(lines, first, selection, &text);
    }
    let (mut before, after) = all[place].split_at(caret.letter);
    let is_row = |line: &Line| line.kind == LineKind::Row;
    let start = new.first()?;
    if !before.text.is_empty() && !is_row(start) {
        // Words go on in the line where they are pasted. A whole line in an empty one stays what it is.
        before.append(new.remove(0));
        new.insert(0, before);
    } else if !before.text.is_empty() {
        new.insert(0, before);
    }
    let mut spot = Spot { line: at + place + new.len() - 1, letter: new.last()?.letters() };
    if is_row(new.last()?) {
        // There has to be a line below a table, to go on writing.
        spot = Spot { line: spot.line + 1, letter: 0 };
        new.push(after);
    } else {
        new.last_mut()?.append(after);
    }
    all.splice(place..=place, new);
    one_place_each(&mut all);
    if all.iter().all(|line| line.origin.is_none()) {
        let origin = old.iter().find_map(|line| line.origin);
        all.iter_mut().find(|line| !is_row(line))?.origin = origin;
    }
    Some((Step::Lines { at, old, new: all }, spot))
}

#[cfg(test)]
mod tests {
    use super::super::text_of;
    use super::*;

    fn line(text: &str, kind: LineKind) -> Line {
        Line { kind, origin: Some(7), ..Line::from(text) }
    }

    fn caret(line: usize, letter: usize) -> Selection {
        Selection::caret(Spot { line, letter })
    }

    fn pasted(lines: &[Line], at: Selection, new: &[Line]) -> (Vec<Line>, (usize, usize)) {
        let mut lines = lines.to_vec();
        let (step, spot) = insert(&lines, 0, at, new.to_vec()).unwrap();
        step.apply(&mut lines).unwrap();
        (lines, (spot.line, spot.letter))
    }

    fn kinds(lines: &[Line]) -> Vec<LineKind> {
        lines.iter().map(|line| line.kind).collect()
    }

    #[test]
    fn copied_lines_are_new_and_keep_what_they_are() {
        let lines = [line("Title", LineKind::Heading(1)), line("item", LineKind::Bullet)];
        let spot = |line, letter| Spot { line, letter };
        let selection = Selection { from: spot(1, 2), to: spot(0, 2) };
        let copied = selected_lines(&lines, 0, selection).unwrap();
        assert_eq!(text_of(&copied), "tle\nit");
        assert_eq!(kinds(&copied), [LineKind::Heading(1), LineKind::Bullet]);
        assert!(copied.iter().all(|line| line.origin.is_none()));
    }

    #[test]
    fn words_go_on_in_their_line_and_whole_lines_stay_what_they_are() {
        let new = [line("Title", LineKind::Heading(1)), line("item", LineKind::Bullet)];
        let (lines, at) = pasted(&["ab".into()], caret(0, 1), &new);
        assert_eq!((text_of(&lines).as_str(), at), ("aTitle\nitemb", (1, 4)));
        assert_eq!(kinds(&lines), [LineKind::Plain, LineKind::Bullet]);
        let (lines, at) = pasted(&["".into()], caret(0, 0), &new);
        assert_eq!((text_of(&lines).as_str(), at), ("Title\nitem", (1, 4)));
        assert_eq!(kinds(&lines), [LineKind::Heading(1), LineKind::Bullet]);
    }

    #[test]
    fn a_table_stays_between_lines_and_is_a_text_in_a_cell() {
        let row = line("a\u{1f}b", LineKind::Row);
        let (lines, at) = pasted(&["xy".into()], caret(0, 1), std::slice::from_ref(&row));
        assert_eq!((text_of(&lines).as_str(), at), ("x\na\u{1f}b\ny", (2, 0)));
        assert_eq!(kinds(&lines), [LineKind::Plain, LineKind::Row, LineKind::Plain]);
        let (lines, _) =
            pasted(std::slice::from_ref(&row), caret(0, 3), std::slice::from_ref(&row));
        assert_eq!((lines.len(), lines[0].text.matches('\u{1f}').count()), (1, 1));
    }
}
