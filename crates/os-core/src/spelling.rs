//! How words are spelled. The OS checks the documents that ask for it, so an app only names a language, see
//! [`crate::UiNode::Document`]. The dictionaries belong to an adapter.
//!
//! Some dictionaries come with SalmOS. The licences of the others don't allow that, so the person can get them
//! from where they are published.

use std::ops::Range;
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::document::Mark;
use crate::{Language, MarkLook, OsError, Spot};

/// The dictionaries of this computer. Only `about` answers at once. The others can take a while, so they are called on
/// a background thread.
#[derive(Clone)]
pub struct Speller {
    pub about: Arc<dyn Fn(Language) -> Dictionary + Send + Sync>,
    /// Gets a dictionary that isn't here, and keeps it.
    pub get: Arc<dyn Fn(Language) -> Result<(), OsError> + Send + Sync>,
    pub check: WrongWords,
    pub suggest: Suggest,
}

/// Which of these words are wrong.
pub type WrongWords =
    Arc<dyn Fn(Language, &[String]) -> Result<Vec<String>, OsError> + Send + Sync>;
/// What somebody could have meant with a wrong word, the best first.
pub type Suggest = Arc<dyn Fn(Language, &str) -> Result<Vec<String>, OsError> + Send + Sync>;

/// What a person has to know before they get a dictionary.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Dictionary {
    pub language: Language,
    /// The language as its speakers write it.
    pub name: String,
    pub is_here: bool,
    /// How much there is to download.
    pub kilobytes: u32,
    /// Such as `GPL-3.0`.
    pub licence: String,
    /// The website that it comes from.
    pub site: String,
}

/// The word where the person is, when it is wrong or one of their own.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WordHere {
    pub from: Spot,
    /// The letter after its last one, in the same line.
    pub to: usize,
    pub word: String,
    /// `None` until they are known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub suggestions: Option<Vec<String>>,
    /// The person has said that it is right.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub is_own: bool,
}

/// The words of a line that somebody can spell wrong, with their places in letters. Left out are addresses, names of
/// files, abbreviations in capitals, whatever has a number in it, and code.
pub fn words_in(text: &str, marks: &[Mark]) -> Vec<(Range<usize>, String)> {
    let letters: Vec<char> = text.chars().collect();
    let is_gap = |letter: &char| letter.is_whitespace() || letter.is_control();
    let mut words = Vec::new();
    let mut at = 0;
    for part in letters.split(is_gap) {
        if !is_address(part) {
            add_words(part, at, &mut words);
        }
        at += part.len() + 1;
    }
    let is_code = |mark: &&Mark| matches!(mark.look, MarkLook::Code | MarkLook::Comment);
    words.retain(|(place, _): &(Range<usize>, String)| {
        !marks.iter().filter(is_code).any(|it| it.from < place.end && place.start < it.to)
    });
    words
}

/// Whether the letters between two spaces are an address, a path or a name in a program.
fn is_address(part: &[char]) -> bool {
    let has_sign = part.iter().any(|it| matches!(it, '@' | '\\' | '_'));
    // `and/or` is one of these too, and nobody misses it.
    let is_inner =
        |it: &[char]| it[0].is_alphanumeric() && matches!(it[1], '.' | '/' | ':') && !is_end(it[2]);
    has_sign || part.windows(3).any(is_inner)
}

/// A sentence can end there, as in `one."`.
fn is_end(letter: char) -> bool {
    !letter.is_alphanumeric() && letter != '/'
}

fn add_words(part: &[char], start: usize, words: &mut Vec<(Range<usize>, String)>) {
    let mut at = 0;
    while at < part.len() {
        let length = part[at..].iter().take_while(|it| belongs_to_word(**it)).count();
        let place = at..at + length;
        at += length.max(1);
        let is_inner = |it: &char| !is_joint(*it);
        let Some(first) = part[place.clone()].iter().position(is_inner) else { continue };
        let last = part[place.clone()].iter().rposition(is_inner).unwrap_or(first);
        let word = &part[place.start + first..=place.start + last];
        let is_shouted = word.len() > 1 && !word.iter().any(|it| it.is_lowercase());
        if word.len() < 2 || is_shouted || word.iter().any(|it| it.is_numeric()) {
            continue;
        }
        let from = start + place.start + first;
        words.push((from..from + word.len(), as_in_dictionary(word)));
    }
}

/// The signs between the parts of a word, as in `don't` and `well-known`.
fn is_joint(letter: char) -> bool {
    matches!(letter, '\'' | '’' | '-' | '\u{ad}')
}

fn belongs_to_word(letter: char) -> bool {
    // An accent can be a letter of its own.
    letter.is_alphanumeric() || is_joint(letter) || ('\u{300}'..'\u{370}').contains(&letter)
}

/// Without the places where a word can be cut, and with the apostrophe of the keyboard.
fn as_in_dictionary(word: &[char]) -> String {
    let letters = word.iter().filter(|it| **it != '\u{ad}');
    letters.map(|it| if *it == '’' { '\'' } else { *it }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(text: &str) -> Vec<String> {
        words_in(text, &[]).into_iter().map(|(_, word)| word).collect()
    }

    #[test]
    fn only_what_somebody_can_spell_wrong_is_a_word() {
        assert_eq!(words("¿Qué tal, “señor”?"), ["Qué", "tal", "señor"]);
        assert_eq!(
            words("I don’t like 'well-known' ones -"),
            ["don't", "like", "well-known", "ones"]
        );
        assert_eq!(words("The end. Next (part)…"), ["The", "end", "Next", "part"]);
        assert_eq!(words("one\u{1f}two\tthree"), ["one", "two", "three"]);
        assert_eq!(words("ca\u{ad}lendar"), ["calendar"]);
        for text in [
            "https://a.example/hte",
            "ana@a.example",
            "src/hte.rs",
            "hte_teh",
            "NASA",
            "b2b",
            "3rd",
        ] {
            assert_eq!(words(text), [""; 0], "{text}");
        }
    }

    #[test]
    fn a_word_knows_its_letters_and_code_has_none() {
        let code = Mark { from: 4, to: 9, look: MarkLook::Code };
        assert_eq!(
            words_in("ñu `teh` “hte”", &[code]),
            [(0..2, "ñu".into()), (10..13, "hte".into())]
        );
    }
}
