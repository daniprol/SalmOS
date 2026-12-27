//! Two people type in the same text, and nobody's letters get lost.
//!
//! An input sends its whole text after every letter. Whoever types while the words of somebody else are
//! still on their way would replace those words. So the message also says what the text was before, in
//! [`WAS`], and the OS puts the change into the text as it is now with [`merged`].

/// The field of the payload with the text before the change. Apps never see it.
pub const WAS: &str = "was";

/// One change of a text. Positions count letters.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Edit {
    pub at: usize,
    pub removed: usize,
    pub added: Vec<char>,
}

impl Edit {
    /// The smallest single change that makes `new` of `old`.
    pub fn between(old: &str, new: &str) -> Edit {
        let (old, new): (Vec<char>, Vec<char>) = (old.chars().collect(), new.chars().collect());
        let same = |(a, b): &(&char, &char)| a == b;
        let at = old.iter().zip(&new).take_while(same).count();
        let ends = old[at..].iter().rev().zip(new[at..].iter().rev());
        let end = ends.take_while(same).count();
        Edit { at, removed: old.len() - at - end, added: new[at..new.len() - end].to_vec() }
    }

    /// Where a caret stands after this change. What is added right at the caret comes after it.
    pub fn moved_caret(&self, position: usize) -> usize {
        if position <= self.at {
            position
        } else if position < self.at + self.removed {
            position.min(self.at + self.added.len())
        } else {
            // A caret at the end of any text has a very large position.
            (position - self.removed).saturating_add(self.added.len())
        }
    }

    /// Where a change of somebody else goes after this one. At the same place, theirs comes second.
    fn moved(&self, position: usize) -> usize {
        if position >= self.at + self.removed {
            position - self.removed + self.added.len()
        } else if position <= self.at {
            position
        } else {
            self.at + self.added.len()
        }
    }
}

/// The text `now` with the change that somebody made when they saw `was` and wrote `typed`.
pub fn merged(was: &str, typed: &str, now: &str) -> String {
    if was == now {
        return typed.into();
    }
    let (mine, theirs) = (Edit::between(was, typed), Edit::between(was, now));
    let (from, to) = (theirs.moved(mine.at), theirs.moved(mine.at + mine.removed));
    let to = if mine.removed == 0 { from } else { to.max(from) };
    let now: Vec<char> = now.chars().collect();
    now[..from].iter().chain(&mine.added).chain(&now[to..]).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_people_who_type_at_once_keep_their_words() {
        for (was, typed, now, both) in [
            ("milk", "milk, eggs", "milk", "milk, eggs"),
            ("milk", "milk!", "oat milk", "oat milk!"),
            ("milk", "oat milk", "milk!", "oat milk!"),
            ("milk", "milk a", "milk b", "milk b a"),
            ("a b c", "a c", "a b c d", "a c d"),
            ("a b c", "a X c", "a b", "a X"),
            ("café", "cafés", "un café", "un cafés"),
            // The app emptied it, such as after Enter.
            ("abc", "abcd", "", "d"),
            ("", "a", "b", "ba"),
        ] {
            assert_eq!(merged(was, typed, now), both, "{was} -> {typed}, now {now}");
        }
    }

    #[test]
    fn a_text_never_breaks() {
        let texts = ["", "a", "ab", "ba", "aab", "abab", "bbaa", "aéa"];
        for was in texts {
            for typed in texts {
                assert_eq!(merged(was, typed, was), typed);
                for now in texts {
                    merged(was, typed, now);
                }
            }
        }
    }

    #[test]
    fn a_caret_stays_at_its_letter() {
        let caret = |old, new, position| Edit::between(old, new).moved_caret(position);
        assert_eq!(caret("milk", "oat milk", 4), 8);
        assert_eq!(caret("milk", "milk and eggs", 4), 4);
        assert_eq!(caret("one two three", "one three", 6), 5);
        assert_eq!(caret("one two three", "one three", 13), 9);
        assert_eq!(caret("", "a file", 0), 0);
        assert_eq!(caret("a", "ab", usize::MAX), usize::MAX);
    }
}
