//! What people have written beside the words of a page, with the answers. A comment is in the line of its words, so it goes
//! along when the line moves, and comes back when somebody takes a change back.
//!
//! In a Word file the words of a comment can go over several lines. Here it is in the one where they end.

use serde::{Deserialize, Serialize};

use super::{Line, Selection};
use crate::typing::Edit;

/// It counts letters from 0, and `to` is the one after the last. Both are the same when it is about a place.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Comment {
    pub from: usize,
    pub to: usize,
    /// Somebody has done what it asks for.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub is_done: bool,
    /// What somebody wrote first, and then the answers. There is always one.
    pub notes: Vec<Note>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Note {
    /// No other one in the document has it.
    pub id: u32,
    pub who: String,
    /// The local time as the file has it: `2026-12-28T10:30:00Z`. It can be empty.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub when: String,
    pub text: String,
}

/// What somebody wants from the comments of a document.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "change", rename_all = "snake_case")]
pub enum CommentChange {
    /// A new one for the first place with these words. Without them it is for `at`, or for what is selected.
    Add {
        text: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        words: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        at: Option<Selection>,
    },
    Answer {
        id: u32,
        text: String,
    },
    /// Whether it is done.
    Resolve {
        id: u32,
        #[serde(default = "yes")]
        done: bool,
    },
    /// Takes away one answer, or a comment with all its answers.
    Remove {
        id: u32,
    },
}

fn yes() -> bool {
    true
}

impl Comment {
    /// The id of what somebody wrote first is that of the whole.
    pub fn id(&self) -> u32 {
        self.notes.first().map_or(0, |note| note.id)
    }

    fn is_same(&self, other: &Comment) -> bool {
        self.id() == other.id()
    }

    /// For whoever reads only texts: `Ana: Why? / Ben: Because`.
    pub fn in_words(&self) -> String {
        let notes = self.notes.iter();
        let words = notes.map(|note| format!("{}: {}", note.who, note.text.replace('\n', " ")));
        words.collect::<Vec<_>>().join(" / ")
    }
}

/// The comments between the letters `from` and `to`, counted from `from`. One that goes on outside of them is there with
/// its part, and one about a place at the edge is on both sides.
pub(super) fn comments_between(comments: &[Comment], from: usize, to: usize) -> Vec<Comment> {
    let part = |it: &Comment| {
        let (start, end) = (it.from.max(from).min(to), it.to.max(from).min(to));
        let is_here = if it.from == it.to { (from..=to).contains(&it.from) } else { start < end };
        is_here.then(|| Comment { from: start - from, to: end - from, ..it.clone() })
    };
    comments.iter().filter_map(part).collect()
}

/// The comments of a line whose text somebody wrote anew. None of them goes away.
pub(super) fn follow(comments: &[Comment], old: &str, new: &str) -> Vec<Comment> {
    if comments.is_empty() || old == new {
        return comments.to_vec();
    }
    let edit = Edit::between(old, new);
    let end = new.chars().count();
    let place = |at| edit.moved_caret(at).min(end);
    let moved = comments.iter().map(|it| {
        // What comes right before its words is not about them.
        let is_pushed = edit.removed == 0 && it.from == edit.at && it.from < it.to;
        let from = if is_pushed { it.from + edit.added.len() } else { place(it.from) };
        Comment { from, to: place(it.to).max(from), ..it.clone() }
    });
    moved.collect()
}

impl Line {
    /// Takes those of a line that was put behind the first `end` letters. When both have a part of the same comment, all
    /// between the parts belongs to it.
    pub(super) fn join_comments(&mut self, others: Vec<Comment>, end: usize) {
        for other in others {
            let other = Comment { from: other.from + end, to: other.to + end, ..other };
            match self.comments.iter_mut().find(|it| it.is_same(&other)) {
                Some(it) if it.from == it.to && other.from == other.to => *it = other,
                Some(it) => it.to = other.to,
                None => self.comments.push(other),
            }
        }
    }
}

/// Leaves each comment in only one of the lines: the first one that has a part of it.
pub(super) fn one_place_each(lines: &mut [Line]) {
    if lines.iter().filter(|line| !line.comments.is_empty()).count() < 2 {
        return;
    }
    let mut known: Vec<u32> = Vec::new();
    for line in lines {
        line.comments.retain(|it| !known.contains(&it.id()));
        known.extend(line.comments.iter().map(Comment::id));
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Spot, Step, put, text_of};
    use super::*;

    fn line(text: &str, from: usize, to: usize) -> Line {
        let note = Note { id: 7, text: "why?".into(), ..Note::default() };
        let comments = vec![Comment { from, to, notes: vec![note], ..Comment::default() }];
        Line { comments, ..Line::from(text) }
    }

    fn places(lines: &[Line]) -> Vec<(usize, usize, usize)> {
        let all = lines.iter().enumerate();
        all.flat_map(|(at, line)| line.comments.iter().map(move |it| (at, it.from, it.to)))
            .collect()
    }

    fn after(
        lines: &[Line],
        from: (usize, usize),
        to: (usize, usize),
        text: &str,
    ) -> (String, Vec<(usize, usize, usize)>) {
        let spot = |(line, letter)| Spot { line, letter };
        let selection = Selection { from: spot(from), to: spot(to) };
        let mut lines = lines.to_vec();
        put(&lines, 0, selection, text).unwrap().0.apply(&mut lines).unwrap();
        (text_of(&lines), places(&lines))
    }

    #[test]
    fn a_comment_stays_with_its_words() {
        let one = [line("one two three", 4, 7)];
        let typed = |at, text| after(&one, (0, at), (0, at), text).1;
        assert_eq!(typed(0, "x"), [(0, 5, 8)]);
        assert_eq!(typed(5, "xy"), [(0, 4, 9)], "in the middle");
        assert_eq!([typed(4, "x"), typed(7, "x")], [[(0, 5, 8)], [(0, 4, 7)]], "at its edges");
        assert_eq!(typed(5, "\n"), [(0, 4, 5)], "it is in one line");
        assert_eq!(typed(3, "\n"), [(1, 1, 4)]);
        assert_eq!(after(&one, (0, 2), (0, 5), "").1, [(0, 2, 4)]);
        assert_eq!(after(&one, (0, 4), (0, 7), "2"), ("one 2 three".into(), vec![]));
        let two = [line("one", 0, 3), Line::from("two")];
        assert_eq!(after(&two, (0, 1), (1, 1), ""), ("owo".into(), vec![(0, 0, 1)]));
    }

    #[test]
    fn a_comment_about_a_place_stays_there() {
        let one = [line("one two", 3, 3)];
        assert_eq!(after(&one, (0, 1), (0, 1), "x").1, [(0, 4, 4)]);
        assert_eq!(after(&one, (0, 3), (0, 3), "x").1, [(0, 4, 4)]);
        assert_eq!(after(&one, (0, 0), (0, 3), "").1, [(0, 0, 0)]);
        assert_eq!(after(&one, (0, 1), (0, 5), "").1, []);
    }

    #[test]
    fn whoever_writes_a_line_anew_leaves_its_comments() {
        let mut lines = vec![line("one two three", 4, 7)];
        let step = |old: &str, new: &str| Step::Lines {
            at: 0,
            old: vec![old.into()],
            new: vec![new.into()],
        };
        let done = step("one two three", "one or two three").filled_in(&lines);
        done.apply(&mut lines).unwrap();
        assert_eq!(places(&lines), [(0, 7, 10)]);
        step("one or two three", "").filled_in(&lines).apply(&mut lines).unwrap();
        assert_eq!(places(&lines), [(0, 0, 0)]);
    }
}
