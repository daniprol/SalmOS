//! The words that somebody searches for, and how well a name or a line fits them.

use nucleo_matcher::pattern::{AtomKind, CaseMatching, Normalization, Pattern};
use nucleo_matcher::{Config, Matcher, Utf32Str};

pub struct Words {
    /// In small letters.
    text: String,
    pattern: Pattern,
    matcher: Matcher,
}

impl Words {
    pub fn new(text: &str) -> Self {
        let text = text.trim().to_lowercase();
        let (case, letters) = (CaseMatching::Ignore, Normalization::Smart);
        let pattern = Pattern::new(&text, case, letters, AtomKind::Fuzzy);
        Words { text, pattern, matcher: Matcher::new(Config::DEFAULT) }
    }

    pub fn as_str(&self) -> &str {
        &self.text
    }

    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }

    /// Whether somebody who types this means the name: it starts with the words, or one of its
    /// own words does.
    pub fn start_a_word_of(&self, name: &str) -> bool {
        let name = name.to_lowercase();
        let starts = name.char_indices().scan(false, |in_word, (at, letter)| {
            let is_start = letter.is_alphanumeric() && !*in_word;
            *in_word = letter.is_alphanumeric();
            Some((at, is_start))
        });
        !self.is_empty()
            && starts
                .filter(|(_, is_start)| *is_start)
                .any(|(at, _)| name[at..].starts_with(&self.text))
    }

    /// How well a name fits, also when letters are left out, as in `wtr` for `Water tracker`.
    /// `None` when it doesn't, or when the letters are only scattered over it.
    pub fn score(&mut self, name: &str) -> Option<u32> {
        let mut buffer = Vec::new();
        let name = Utf32Str::new(name, &mut buffer);
        let mut total = 0;
        for word in &self.pattern.atoms {
            let mut places = Vec::new();
            let score = word.indices(name, &mut self.matcher, &mut places)?;
            let width = places.iter().max()? - places.iter().min()? + 1;
            if width as usize > places.len() * 2 + 3 {
                return None;
            }
            total += u32::from(score);
        }
        (total > 0).then_some(total)
    }

    /// Whether every word is somewhere in the text, in any order.
    pub fn are_all_in(&self, text: &str) -> bool {
        let text = text.to_lowercase();
        !self.is_empty() && self.text.split_whitespace().all(|word| text.contains(word))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_is_meant_when_one_of_its_words_starts_like_this() {
        for (words, name, is_meant) in [
            ("no", "Notes", true),
            ("TRACK", "Water tracker", true),
            ("water tr", "Water tracker", true),
            ("ideas.t", "ideas.txt", true),
            ("do", "To-do", true),
            ("otes", "Notes", false),
            ("notes that I need", "Notes", false),
            ("", "Notes", false),
            ("é", "Été", true),
        ] {
            assert_eq!(Words::new(words).start_a_word_of(name), is_meant, "{words} in {name}");
        }
    }

    #[test]
    fn letters_can_be_left_out_but_a_few_scattered_ones_are_no_match() {
        for (words, name) in [
            ("clc", "Calculator"),
            ("wtr", "Water tracker"),
            ("wt", "Water tracker"),
            ("setings", "Settings"),
        ] {
            assert!(Words::new(words).score(name).is_some(), "{words} in {name}");
        }
        for (words, name) in [
            ("add tags", "Administration for dogs and cats"),
            ("timer", "Trip itinerary member"),
            ("budget", "big update targets"),
            ("make a timer", "Notes"),
        ] {
            assert_eq!(Words::new(words).score(name), None, "{words} in {name}");
        }
    }

    #[test]
    fn a_line_has_the_words_in_any_order() {
        let words = Words::new("Milk  buy");
        assert!(words.are_all_in("Remember to BUY oat milk"));
        assert!(!words.are_all_in("milk"));
        assert!(!Words::new(" ").are_all_in("anything"));
    }
}
