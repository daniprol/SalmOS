//! Files that are no text and still open as documents, such as those of other office programs.
//!
//! The lines are what people work with, and the bytes of the file are what they came from. A line knows which one
//! it was in the file, see [`Line::origin`], so an adapter can change the file only where a line is
//! different, and leave everything alone that it doesn't understand.

use std::sync::Arc;

use serde::{Deserialize, Serialize};

use super::cells::CELL;
use super::columns::{Rewritten, follow_columns, knows_its_columns, moved_columns};
use super::comments::follow;
use super::kept_looks::kept_looks;
use super::{Align, Line, LineKind, Seen, Step};
use crate::diff::{old_index, same_ends};
use crate::error::OsError;
use crate::picture::PictureInText;

/// The lines of a file, or why there are none.
pub type FileReader = Arc<dyn Fn(&[u8]) -> Result<FileLines, OsError> + Send + Sync>;
/// The new bytes of a file, made from those that it had when its lines were read, and from the lines as they
/// are now. When something would get lost, it is an error that says what, and nothing is saved.
pub type FileWriter = Arc<dyn Fn(&[u8], &[Line]) -> Result<Vec<u8>, OsError> + Send + Sync>;

/// The pictures in the bytes of a file, for the letters that stand for them in its lines. All of them together have at
/// most so many pixels. Those that nobody here can show are left out.
pub type PictureFinder =
    Arc<dyn Fn(&[u8], u32) -> Result<Vec<PictureInText>, OsError> + Send + Sync>;

/// A file with one more picture, which is at its end, and the letter that stands for it. Gets the file and that of the
/// picture. All other lines and letters are the same as before, so an open document can go on with the new file, and
/// has the picture where somebody wants it.
pub type PictureAdder = Arc<dyn Fn(&[u8], &[u8]) -> Result<(Vec<u8>, char), OsError> + Send + Sync>;

/// How one kind of file becomes lines, and lines that file. Both can take seconds, and the files come from
/// anywhere, so they are called on a background thread, and nothing in a file may stop them for ever.
#[derive(Clone)]
pub struct FileFormat {
    /// The endings of its names, in small letters: `docx`.
    pub endings: &'static [&'static str],
    pub read: FileReader,
    pub write: FileWriter,
    /// They come after the lines, because they can take longer and somebody may want more pixels than others.
    /// `None` for files that show no pictures.
    pub pictures: Option<PictureFinder>,
    /// `None` for files where nobody can put a picture.
    pub add_picture: Option<PictureAdder>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct FileLines {
    /// Each one with its [`Line::origin`]: which line it is, from 0.
    pub lines: Vec<Line>,
    /// Why the file can only be looked at.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub read_only: Option<String>,
}

/// Makes the bytes of a PDF from a document that is there as a whole. It takes a while, so it is called on a
/// background thread.
pub type Printer = Arc<dyn Fn(&Seen) -> Result<Vec<u8>, OsError> + Send + Sync>;

impl Line {
    /// Whether it says nothing about itself but its text, as when an agent writes a line.
    pub fn is_bare(&self) -> bool {
        self.origin.is_none()
            && self.marks.is_empty()
            && self.comments.is_empty()
            && self.cells.is_empty()
            && self.kind == LineKind::Plain
            && self.list.is_usual()
            && self.align == Align::Start
    }

    /// Whether somebody who wrote this line can mean `other`, which has more to say about itself.
    pub fn can_mean(&self, other: &Line) -> bool {
        (self.text == other.text || self.is_bare() && self.text == other.in_words())
            && (self.origin.is_none() || self.origin == other.origin)
            && (self.is_bare() || self.is_same_row_as(other))
    }
}

impl Step {
    /// The same step for a document that knows more about its lines than whoever made the step. An old line
    /// becomes the one that is really there. A new one takes the place of an old one where that is clear, so it
    /// stays the same line for its file. `lines` is the whole document.
    pub fn filled_in(mut self, lines: &[Line]) -> Self {
        let Step::Lines { at, old, new } = &mut self;
        if old.is_empty() {
            new.iter_mut()
                .filter(|line| line.origin.is_none())
                .for_each(|it| it.read_words(&[], lines));
        }
        let Some(here) = at.checked_add(old.len()).and_then(|end| lines.get(*at..end)) else {
            return self;
        };
        // Nothing to fill in when the old lines are not those that whoever made the step meant, or when they are
        // just as the step says, so that it knew all about them.
        let is_meant = old.iter().zip(here).all(|(old, here)| old.can_mean(here));
        if !is_meant || here == &old[..] {
            return self;
        }
        for line in new.iter_mut().filter(|line| line.origin.is_none()) {
            line.read_words(here, lines);
        }
        let (_, after) = same_ends(new, here, |new, old| new.text == old.text);
        let (new_end, old_end) = (new.len() - after, here.len() - after);
        let mut rows = Vec::new();
        for (index, line) in new.iter_mut().enumerate() {
            if line.origin.is_none() {
                let from = old_index(index, old_end, new_end);
                fill_in_line(line, from, here, old, &mut rows);
            }
        }
        follow_columns(rows);
        *old = here.to_vec();
        self
    }
}

/// Gives a new line that says nothing about where it comes from what the line `here[from]` of the file had, whose place
/// it takes. `old[from]` is that line as whoever made the step saw it. A row whose cells may have to follow those of
/// the file goes to `rows`.
fn fill_in_line<'l>(
    line: &'l mut Line,
    from: Option<usize>,
    here: &'l [Line],
    old: &[Line],
    rows: &mut Vec<Rewritten<'l>>,
) {
    let Some(from) = from.filter(|from| *from < here.len()) else {
        // One more row of a table, which gets the cells of a row that is there.
        let row = here.iter().find(|line| line.kind == LineKind::Row);
        if let Some(row) = row
            && line.is_bare()
            && line.text.contains(CELL)
        {
            (line.kind, line.cells) = (LineKind::Row, row.cells.clone());
            rows.push(Rewritten { was: row, now: line });
        }
        return;
    };
    let (was, before) = (&here[from], &old[from]);
    let (is_bare, is_row) = (line.is_bare(), line.kind == LineKind::Row);
    line.origin = was.origin;
    if is_bare {
        (line.kind, line.align) = (was.kind, was.align);
        line.list.clone_from(&was.list);
        line.marks = kept_looks(&was.marks, &was.text, &line.text);
        line.comments = follow(&was.comments, &was.text, &line.text);
        line.cells.clone_from(&was.cells);
        rows.push(Rewritten { was, now: line });
    } else if is_row && line.cells.is_empty() {
        line.cells.clone_from(&was.cells);
        rows.push(Rewritten { was, now: line });
    } else if is_row && knows_its_columns(before) && before.cells != was.cells {
        line.cells = moved_columns(&line.cells, before, was, line.cell_count());
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Mark, MarkLook, Selection, Spot, put};
    use super::*;

    fn lines(texts: &[&str]) -> Vec<Line> {
        let lines = texts.iter().enumerate();
        lines.map(|(at, text)| Line { origin: Some(at as u64), ..Line::from(*text) }).collect()
    }

    fn origins(lines: &[Line]) -> Vec<(&str, Option<u64>)> {
        lines.iter().map(|line| (line.text.as_str(), line.origin)).collect()
    }

    /// What is in the document after a step with nothing but texts.
    fn after(at: usize, old: &[&str], new: &[&str]) -> Vec<(String, Option<u64>)> {
        let bare = |texts: &[&str]| texts.iter().map(|text| Line::from(*text)).collect();
        let mut all = lines(&["a", "b", "c", "d"]);
        Step::Lines { at, old: bare(old), new: bare(new) }.filled_in(&all).apply(&mut all).unwrap();
        origins(&all).into_iter().map(|(text, origin)| (text.into(), origin)).collect()
    }

    #[test]
    fn new_texts_keep_the_origin_of_the_lines_that_they_replace() {
        let expect = |found: Vec<(String, Option<u64>)>, wanted: &[(&str, Option<u64>)]| {
            let found: Vec<_> = found.iter().map(|(text, at)| (text.as_str(), *at)).collect();
            assert_eq!(found, wanted);
        };
        let (a, b, c, d) = (Some(0), Some(1), Some(2), Some(3));
        expect(after(1, &["b"], &["B"]), &[("a", a), ("B", b), ("c", c), ("d", d)]);
        expect(
            after(1, &["b"], &["x", "b"]),
            &[("a", a), ("x", None), ("b", b), ("c", c), ("d", d)],
        );
        expect(
            after(1, &["b"], &["b", "x"]),
            &[("a", a), ("b", b), ("x", None), ("c", c), ("d", d)],
        );
        expect(after(0, &["a", "b", "c"], &["a", "c"]), &[("a", a), ("c", c), ("d", d)]);
        expect(after(2, &[], &["x"]), &[("a", a), ("b", b), ("x", None), ("c", c), ("d", d)]);
    }

    #[test]
    fn a_step_from_before_the_file_was_read_again_finds_its_lines() {
        let all = lines(&["a", "b"]);
        let title = |text: &str| Line { kind: LineKind::Heading(1), ..Line::from(text) };
        let step = Step::Lines { at: 0, old: vec![title("a")], new: vec![title("A")] };
        assert_eq!(step.clone().filled_in(&all), step, "it is no title");
        let step = Step::Lines { at: 1, old: vec!["b".into()], new: vec![title("b")] };
        let Step::Lines { new, .. } = step.filled_in(&all);
        assert_eq!(new, [Line { origin: Some(1), ..title("b") }]);
    }

    #[test]
    fn a_line_with_the_same_text_keeps_its_marks() {
        let mark = Mark { from: 0, to: 1, look: MarkLook::Bold };
        let all = vec![Line { marks: vec![mark], ..Line::from("a") }];
        let step = Step::Lines { at: 0, old: vec!["a".into()], new: vec!["a".into(), "b".into()] };
        let Step::Lines { old, new, .. } = step.filled_in(&all);
        assert_eq!((old, &new[0].marks), (all, &vec![mark]));
        assert!(new[1].is_bare());
    }

    #[test]
    fn a_paragraph_stays_itself_whatever_somebody_types_in_it() {
        let spot = |line, letter| Spot { line, letter };
        let typed = |from: (usize, usize), to: (usize, usize), text: &str| {
            let mut all = lines(&["one", "two", "three"]);
            let selection = Selection { from: spot(from.0, from.1), to: spot(to.0, to.1) };
            let (step, _) = put(&all, 0, selection, text).unwrap();
            step.apply(&mut all).unwrap();
            all.iter().map(|line| line.origin).collect::<Vec<_>>()
        };
        let (one, two, three) = (Some(0), Some(1), Some(2));
        assert_eq!(typed((1, 1), (1, 1), "x"), [one, two, three]);
        assert_eq!(typed((1, 0), (1, 3), "x"), [one, two, three], "a new text for all of it");
        assert_eq!(typed((1, 1), (1, 1), "\n"), [one, two, None, three], "the first half");
        assert_eq!(typed((1, 0), (1, 0), "\n"), [one, None, two, three], "a line above it");
        assert_eq!(typed((1, 3), (1, 3), "\n"), [one, two, None, three], "a line below it");
        assert_eq!(typed((0, 3), (1, 0), ""), [one, three], "joined");
        assert_eq!(typed((0, 0), (1, 0), ""), [two, three], "the whole line is gone");
    }
}
