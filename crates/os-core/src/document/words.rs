//! Finding words in the lines of a document, and putting others in their place.

use std::ops::Range;

use serde::{Deserialize, Serialize};

use super::{Comment, Line, Mark, Selection, Spot, Step};

/// Words to look for. Without a capital letter in them, `Milk` is found for `milk` too.
pub struct Words {
    letters: Vec<char>,
    is_exact: bool,
}

/// Other words for what is found.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Replace {
    pub words: String,
    pub with: String,
    /// Only what is selected here, when it is one of the places. Without it, all of them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<Selection>,
}

/// Where words are in a document, seen from a place in it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Places {
    pub total: usize,
    /// The next one and its number, counted from 0.
    pub next: Option<(usize, Selection)>,
}

/// The word around or beside a place, which counts letters.
pub fn word_at(text: &str, at: usize) -> Option<Range<usize>> {
    let letters: Vec<char> = text.chars().collect();
    let is_word = |letter: &char| letter.is_alphanumeric();
    let before = letters[..at.min(letters.len())].iter().rev().take_while(|it| is_word(it)).count();
    let after = letters.iter().skip(at).take_while(|it| is_word(it)).count();
    (before + after > 0).then(|| at - before..at + after)
}

impl Words {
    pub fn new(words: &str) -> Self {
        let is_exact = words.chars().any(char::is_uppercase);
        Words { letters: words.chars().collect(), is_exact }
    }

    /// The places in one line, in letters.
    pub fn in_line(&self, text: &str) -> Vec<Range<usize>> {
        let count = self.letters.len();
        if count == 0 || text.len() < count {
            return Vec::new();
        }
        // One letter stays one letter, so that the places are right.
        let small = |letter: char| {
            if self.is_exact { letter } else { letter.to_lowercase().next().unwrap_or(letter) }
        };
        let letters: Vec<char> = text.chars().map(small).collect();
        let mut found = Vec::new();
        let mut at = 0;
        while at + count <= letters.len() {
            if letters[at..at + count] == self.letters {
                found.push(at..at + count);
                at += count;
            } else {
                at += 1;
            }
        }
        found
    }

    /// How many places there are, and the next one after what is selected, or the last one before it. After
    /// the last one comes the first again.
    pub fn places(&self, lines: &[Line], from: Selection, back: bool) -> Places {
        let (start, end) = from.ends();
        let mut total = 0;
        let (mut first, mut last, mut before, mut after) = (None, None, None, None);
        for (line, Line { text, .. }) in lines.iter().enumerate() {
            for range in self.in_line(text) {
                let place = Selection {
                    from: Spot { line, letter: range.start },
                    to: Spot { line, letter: range.end },
                };
                let it = Some((total, place));
                first = first.or(it);
                last = it;
                if place.to <= start {
                    before = it;
                }
                if place.from >= end {
                    after = after.or(it);
                }
                total += 1;
            }
        }
        Places { total, next: if back { before.or(last) } else { after.or(first) } }
    }
}

impl Replace {
    /// The steps that do it: one for each group of lines. None when there is nothing to replace.
    pub fn steps(&self, lines: &[Line]) -> Vec<Step> {
        let words = Words::new(&self.words);
        let is_meant = |line: usize, range: &Range<usize>| {
            self.at.is_none_or(|at| {
                let (from, to) = at.ends();
                (from, to) == (Spot { line, letter: range.start }, Spot { line, letter: range.end })
            })
        };
        let lines_in_question = match self.at {
            Some(at) => at.from.line.min(lines.len())..(at.from.line + 1).min(lines.len()),
            None => 0..lines.len(),
        };
        let mut steps: Vec<Step> = Vec::new();
        let mut added = 0;
        for at in lines_in_question {
            let mut places = words.in_line(&lines[at].text);
            places.retain(|range| is_meant(at, range));
            if places.is_empty() {
                continue;
            }
            let new = self.in_line(&lines[at], &places);
            match steps.last_mut() {
                Some(Step::Lines { at: start, old, new: news })
                    if *start + news.len() == at + added =>
                {
                    old.push(lines[at].clone());
                    added += new.len() - 1;
                    news.extend(new);
                }
                _ => {
                    let more = new.len() - 1;
                    steps.push(Step::Lines { at: at + added, old: vec![lines[at].clone()], new });
                    added += more;
                }
            }
        }
        steps
    }

    /// The line with the other words at these places, in the looks of those that were there. It is more lines when the
    /// new words have some.
    fn in_line(&self, line: &Line, places: &[Range<usize>]) -> Vec<Line> {
        let mut done = line.clone();
        for range in places.iter().rev() {
            let (mut before, rest) = done.split_at(range.start);
            let (old, after) = rest.split_at(range.len());
            let end = self.with.chars().count();
            let looks = old.marks.iter().filter(|mark| mark.from == 0);
            let len = range.len();
            let comments = old.comments.iter().map(|it| Comment {
                from: it.from.min(end),
                to: if it.to == len { end } else { it.to.min(end) },
                ..it.clone()
            });
            before.append(Line {
                text: self.with.clone(),
                marks: looks.map(|mark| Mark { to: end, ..*mark }).filter(|it| it.to > 0).collect(),
                comments: comments.filter(|it| it.from < it.to).collect(),
                ..Line::default()
            });
            before.append(after);
            done = before;
        }
        let mut lines = Vec::new();
        while let Some(end) = done.text.chars().position(|letter| letter == '\n') {
            let (before, rest) = done.split_at(end);
            lines.push(before);
            done = rest.split_at(1).1;
        }
        lines.push(done);
        lines[0].origin = line.origin;
        if lines.len() == 1 {
            lines[0].cells.clone_from(&line.cells);
        }
        lines
    }

    /// The text with the other words at these places.
    pub fn in_text(&self, text: &str, places: &[Range<usize>]) -> String {
        let mut letters = text.chars();
        let mut done = String::with_capacity(text.len());
        let mut at = 0;
        for range in places {
            done.extend(letters.by_ref().take(range.start - at));
            done.push_str(&self.with);
            letters.by_ref().take(range.len()).for_each(drop);
            at = range.end;
        }
        done.extend(letters);
        done
    }
}

#[cfg(test)]
mod tests {
    use super::super::{LineKind, MarkLook, lines_of};
    use super::*;

    fn place(line: usize, from: usize, to: usize) -> Selection {
        Selection { from: Spot { line, letter: from }, to: Spot { line, letter: to } }
    }

    fn after(text: &str, replace: &Replace) -> (String, usize) {
        let mut lines = lines_of(text);
        let steps = replace.steps(&lines);
        steps.iter().for_each(|step| step.apply(&mut lines).unwrap());
        (super::super::text_of(&lines), steps.len())
    }

    fn replace(words: &str, with: &str) -> Replace {
        Replace { words: words.into(), with: with.into(), at: None }
    }

    #[test]
    fn capitals_count_only_when_somebody_writes_them() {
        let found = |words: &str, line: &str| -> Vec<(usize, usize)> {
            Words::new(words).in_line(line).into_iter().map(|it| (it.start, it.end)).collect()
        };
        assert_eq!(found("milk", "Milk, milk"), [(0, 4), (6, 10)]);
        assert_eq!(found("Milk", "Milk, milk"), [(0, 4)]);
        assert_eq!(found("é", "CAFÉ café"), [(3, 4), (8, 9)]);
        assert_eq!(found("aa", "aaa"), [(0, 2)]);
        assert_eq!(found("", "milk"), []);
    }

    #[test]
    fn the_next_place_comes_after_the_selected_one_and_goes_around() {
        let lines = lines_of("a b a\nb\na");
        let words = Words::new("a");
        let next = |from, back| words.places(&lines, from, back).next.unwrap();
        assert_eq!(next(Selection::default(), false), (0, place(0, 0, 1)));
        assert_eq!(next(place(0, 0, 1), false), (1, place(0, 4, 5)));
        assert_eq!(next(place(2, 0, 1), false), (0, place(0, 0, 1)));
        assert_eq!(next(place(0, 0, 1), true), (2, place(2, 0, 1)));
        assert_eq!(words.places(&lines, place(2, 0, 1), true).total, 3);
        assert_eq!(Words::new("x").places(&lines, place(0, 0, 0), false), Places::default());
    }

    #[test]
    fn all_places_are_replaced_with_a_step_for_each_group_of_lines() {
        assert_eq!(after("a b a\na\nb\nca", &replace("a", "é")), ("é b é\né\nb\ncé".into(), 2));
        // More lines than before move the ones below.
        assert_eq!(after("a\na\nb\na", &replace("a", "1\n2")), ("1\n2\n1\n2\nb\n1\n2".into(), 2));
        assert_eq!(after("b", &replace("a", "c")), ("b".into(), 0));
    }

    #[test]
    fn one_place_is_replaced_only_when_the_words_are_there() {
        let one = |at| Replace { at: Some(at), ..replace("a", "x") };
        assert_eq!(after("a a", &one(place(0, 2, 3))).0, "a x");
        assert_eq!(after("a a", &one(place(0, 1, 2))).1, 0);
        assert_eq!(after("a a", &one(place(7, 1, 2))).1, 0);
    }

    #[test]
    fn other_words_have_the_looks_of_those_that_were_there() {
        let bold = |from, to| Mark { from, to, look: MarkLook::Bold };
        let line = Line {
            kind: LineKind::Row,
            marks: vec![bold(0, 4)],
            origin: Some(7),
            ..Line::from("[it] and [it]")
        };
        let replace = |with: &str| Replace { words: "[it]".into(), with: with.into(), at: None };
        let new = |with: &str| {
            let Step::Lines { new, .. } =
                replace(with).steps(std::slice::from_ref(&line)).remove(0);
            new
        };
        let expected = Line { marks: vec![bold(0, 3)], text: "tea and tea".into(), ..line.clone() };
        assert_eq!(new("tea"), [expected]);
        assert_eq!(new("")[0].marks, []);
        let two: Vec<_> =
            new("a\nb").into_iter().map(|it| (it.text, it.marks, it.origin)).collect();
        let expected = [
            ("a", vec![bold(0, 1)], Some(7)),
            ("b and a", vec![bold(0, 1)], None),
            ("b", vec![], None),
        ];
        assert_eq!(two, expected.map(|(text, marks, origin)| (text.to_string(), marks, origin)));
    }
}
