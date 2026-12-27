//! One change of a document, with the lines from before and after it.

use serde::{Deserialize, Serialize};

use super::Line;
use crate::error::OsError;
use crate::language::tr;
use crate::typing::merged;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "step", rename_all = "snake_case")]
pub enum Step {
    /// The lines `new` take the place of the lines `old`, which begin at the line `at`, from 0.
    Lines {
        at: usize,
        #[serde(default)]
        old: Vec<Line>,
        #[serde(default)]
        new: Vec<Line>,
    },
}

impl Step {
    /// The smallest single step from one list of lines to another. `None` when they are the same.
    pub fn between(old: &[Line], new: &[Line]) -> Option<Step> {
        let at = old.iter().zip(new).take_while(|(a, b)| a == b).count();
        if at == old.len() && at == new.len() {
            return None;
        }
        let ends = old[at..].iter().rev().zip(new[at..].iter().rev());
        let end = ends.take_while(|(a, b)| a == b).count();
        Some(Step::Lines {
            at,
            old: old[at..old.len() - end].to_vec(),
            new: new[at..new.len() - end].to_vec(),
        })
    }

    /// The step that takes this one back.
    pub fn turned(&self) -> Step {
        let Step::Lines { at, old, new } = self;
        Step::Lines { at: *at, old: new.clone(), new: old.clone() }
    }

    /// The same step in a document that has so many more lines before it.
    pub fn moved_by(self, more: usize) -> Step {
        let Step::Lines { at, old, new } = self;
        Step::Lines { at: at.saturating_add(more), old, new }
    }

    /// Whether the old lines are where the step says.
    pub fn fits(&self, lines: &[Line]) -> bool {
        let Step::Lines { at, old, .. } = self;
        at.checked_add(old.len()).and_then(|end| lines.get(*at..end)).is_some_and(|it| it == old)
    }

    /// Changes the lines. When the old ones are not there any more, nothing happens.
    pub fn apply(&self, lines: &mut Vec<Line>) -> Result<(), OsError> {
        if !self.fits(lines) {
            return Err(OsError::Invalid(tr("somebody else has changed these lines").into()));
        }
        let Step::Lines { at, old, new } = self;
        // Without one, the caret would have no place, and the step no way back.
        if new.is_empty() && old.len() == lines.len() {
            return Err(OsError::Invalid(
                "a document has at least one line, also an empty one".into(),
            ));
        }
        lines.splice(*at..at + old.len(), new.iter().cloned());
        Ok(())
    }

    /// The same step in a document where somebody else did `other` in the meantime. `None` when both are
    /// about the same lines.
    pub fn after(&self, other: &Step) -> Option<Step> {
        let Step::Lines { at, old, new } = self;
        let Step::Lines { at: from, old: gone, new: added } = other;
        if at + old.len() <= *from && !(old.is_empty() && at == from) {
            return Some(self.clone());
        }
        if *at < from + gone.len() {
            return None;
        }
        let at = at - gone.len() + added.len();
        Some(Step::Lines { at, old: old.clone(), new: new.clone() })
    }

    /// The same step when somebody else changed the same single line: both changes stay, letter by letter.
    /// `now` is the line as it is.
    pub fn merged_into(&self, now: &Line) -> Option<Step> {
        let Step::Lines { at, old, new } = self;
        let ([was], [typed]) = (&old[..], &new[..]) else { return None };
        // Marks count letters, and nobody knows where they are in a text that two people wrote.
        if ![was, typed, now].iter().all(|line| line.marks.is_empty()) {
            return None;
        }
        let text = merged(&was.text, &typed.text, &now.text);
        let new = vec![Line { text, ..now.clone() }];
        Some(Step::Lines { at: *at, old: vec![now.clone()], new })
    }

    /// Makes this step do what `next` does after it, too. Returns whether that was possible: they have to
    /// touch each other.
    pub fn join(&mut self, next: &Step) -> bool {
        let Step::Lines { at, old, new } = self;
        let Step::Lines { at: from, old: gone, new: added } = next;
        let (end, next_end) = (*at + new.len(), from + gone.len());
        if *from > end || next_end < *at {
            return false;
        }
        // What `next` changes above and below was there before both steps.
        let above = at.saturating_sub(*from);
        let below = next_end.saturating_sub(end);
        let kept_above = from.saturating_sub(*at);
        let kept_below = end.saturating_sub(next_end);
        let last = new.len();
        let mut joined = new[..kept_above.min(last)].to_vec();
        joined.extend(added.iter().cloned());
        joined.extend(new[last - kept_below.min(last)..].iter().cloned());
        old.splice(..0, gone[..above].iter().cloned());
        old.extend(gone[gone.len() - below..].iter().cloned());
        *new = joined;
        *at = (*at).min(*from);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::super::{lines_of, text_of};
    use super::*;

    fn step(at: usize, old: &str, new: &str) -> Step {
        let lines = |text: &str| text.split_whitespace().map(Line::from).collect();
        Step::Lines { at, old: lines(old), new: lines(new) }
    }

    fn texts() -> Vec<Vec<Line>> {
        let texts = ["", "a", "a\nb", "b\na", "a\na\nb", "a\nb\na\nb", "b\n\na", "c\na\nb\nc"];
        texts.iter().map(|text| lines_of(text)).collect()
    }

    #[test]
    fn a_text_survives_a_round_trip() {
        for text in ["", "\n", "a", "a\n", "a\n\nb\n"] {
            assert_eq!(text_of(&lines_of(text)), text);
        }
    }

    #[test]
    fn a_step_works_in_both_directions() {
        for old in texts() {
            for new in texts() {
                let Some(step) = Step::between(&old, &new) else {
                    assert_eq!(old, new);
                    continue;
                };
                let mut lines = old.clone();
                step.apply(&mut lines).unwrap();
                assert_eq!(lines, new);
                step.turned().apply(&mut lines).unwrap();
                assert_eq!(lines, old);
            }
        }
    }

    #[test]
    fn steps_that_touch_each_other_become_one() {
        for start in texts() {
            for middle in texts() {
                for end in texts() {
                    let (Some(mut one), Some(two)) =
                        (Step::between(&start, &middle), Step::between(&middle, &end))
                    else {
                        continue;
                    };
                    let was = one.clone();
                    let mut lines = start.clone();
                    if one.join(&two) {
                        one.apply(&mut lines).unwrap();
                        assert_eq!(lines, end, "{was:?} and {two:?}");
                    } else {
                        assert_eq!(one, was);
                    }
                }
            }
        }
    }

    #[test]
    fn a_step_moves_when_others_add_lines_above() {
        let mine = step(3, "d", "D");
        assert_eq!(mine.after(&step(0, "", "x y")), Some(step(5, "d", "D")));
        assert_eq!(mine.after(&step(1, "b c", "")), Some(step(1, "d", "D")));
        assert_eq!(mine.after(&step(4, "e", "E")), Some(mine.clone()));
        assert_eq!(mine.after(&step(2, "c d", "x")), None);
        assert_eq!(step(2, "", "x").after(&step(2, "", "y z")), Some(step(4, "", "x")));
    }

    #[test]
    fn nothing_happens_when_the_old_lines_are_gone() {
        let mut lines = lines_of("a\nb");
        for wrong in
            [step(0, "b", "x"), step(1, "b c", ""), step(usize::MAX, "a", ""), step(3, "", "x")]
        {
            assert!(wrong.apply(&mut lines).is_err(), "{wrong:?}");
        }
        assert_eq!(text_of(&lines), "a\nb");
        assert!(step(0, "a b", "").apply(&mut lines).is_err(), "there is always a line");
    }

    #[test]
    fn two_people_in_one_line_keep_their_words() {
        let typed = Step::Lines { at: 4, old: vec!["milk".into()], new: vec!["milk!".into()] };
        let both = typed.merged_into(&"oat milk".into()).unwrap();
        let (old, new) = (vec!["oat milk".into()], vec!["oat milk!".into()]);
        assert_eq!(both, Step::Lines { at: 4, old, new });
        assert_eq!(step(4, "a b", "a").merged_into(&"a".into()), None);
    }

    #[test]
    fn a_plain_line_can_be_written_as_its_text() {
        let json = r#"{"step":"lines","at":0,"new":["a",{"text":"b","kind":{"heading":1}}]}"#;
        let Step::Lines { new, .. } = serde_json::from_str(json).unwrap();
        assert_eq!(new[0], "a".into());
        assert_eq!(new[1].kind, super::super::LineKind::Heading(1));
        assert_eq!(serde_json::to_string(&new[0]).unwrap(), r#"{"text":"a"}"#);
    }
}
