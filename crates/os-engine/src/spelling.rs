//! What the OS knows about words: which ones are wrong, what somebody could have meant, and which ones the person has
//! called right. Whoever shows text asks [`Spelling::wrong_in`] and gives new words to [`Runtime::check_words`], as
//! [`crate::documents`] does.
//!
//! The dictionaries are slow to read, so they work on a background thread. A word counts as right until there is an
//! answer, and an answer is kept, because most words come again.

use std::collections::{BTreeSet, HashMap, HashSet};

use os_core::document::Mark;
use os_core::spelling::words_in;
use os_core::{Command, Dictionary, Language, MarkLook, Message, OsError, Speller, tr, tr_with};
use serde_json::json;

use crate::desktop::text;
use crate::effects::{Outcome, Request};
use crate::jobs::JobResult;
use crate::runtime::Runtime;

const OWN_WORDS: &str = "own_words";
/// Then all is forgotten and checked again when somebody sees it.
const MOST_WORDS: usize = 200_000;
/// A word of a person that is longer is no word.
const LONGEST_WORD: usize = 100;

#[derive(Default)]
pub(crate) struct Spelling {
    speller: Option<Speller>,
    /// The words that the person called right.
    own: BTreeSet<String>,
    /// Whether a word is wrong. `None` while somebody looks it up.
    known: HashMap<(&'static str, String), Option<bool>>,
    /// What somebody could have meant with a wrong word.
    suggestions: HashMap<(&'static str, String), Option<Vec<String>>>,
    /// The languages whose dictionary can't be read. The person has heard of it.
    broken: HashSet<&'static str>,
}

/// A word in a line, and what is known about it.
pub(crate) struct Spelled {
    pub mark: Mark,
    pub word: String,
    pub is_own: bool,
}

impl Spelling {
    pub fn new(speller: Option<Speller>) -> Self {
        Spelling { speller, ..Self::default() }
    }

    /// `None` when this SalmOS has no dictionaries at all.
    pub fn about(&self, language: Language) -> Option<Dictionary> {
        self.speller.as_ref().map(|speller| (speller.about)(language))
    }

    pub fn can_check(&self, language: Language) -> bool {
        !self.broken.contains(language.code()) && self.about(language).is_some_and(|it| it.is_here)
    }

    /// Also at the start of a sentence.
    fn is_own(&self, word: &str) -> bool {
        self.own.contains(word) || self.own.contains(&word.to_lowercase())
    }

    /// The words of a line that are wrong, and those that would be without the person. `marks` say what is code.
    pub fn wrong_in(&self, text: &str, marks: &[Mark], language: Language) -> Vec<Spelled> {
        let words = words_in(text, marks).into_iter().filter_map(|(place, word)| {
            let is_own = self.is_own(&word);
            let known = (language.code(), word);
            let is_wrong = is_own || self.known.get(&known) == Some(&Some(true));
            let mark = Mark { from: place.start, to: place.end, look: MarkLook::Problem };
            is_wrong.then_some(Spelled { mark, word: known.1, is_own })
        });
        words.collect()
    }

    pub fn suggestions(&self, word: &str, language: Language) -> Option<Vec<String>> {
        self.suggestions.get(&(language.code(), word.to_string())).cloned().flatten()
    }

    /// Whether the person calls a word right from now on, or no longer.
    fn learn(&mut self, word: &str, forget: bool) -> Result<(), OsError> {
        let is_word = matches!(&words_in(word, &[])[..], [(_, only)] if only == word);
        if !is_word || word.len() > LONGEST_WORD {
            return Err(OsError::Invalid(format!("`{word}` is not a word")));
        }
        if forget {
            self.own.remove(word);
            self.own.remove(&word.to_lowercase());
        } else {
            self.own.insert(word.into());
        }
        Ok(())
    }
}

impl Runtime {
    pub(crate) fn load_own_words(&mut self) -> Result<(), OsError> {
        let saved = self.store.value(OWN_WORDS)?;
        self.spelling.own =
            saved.and_then(|value| serde_json::from_value(value).ok()).unwrap_or_default();
        Ok(())
    }

    /// `os.learn_word`.
    pub(crate) fn learn_word(&mut self, message: &Message) -> Result<(), OsError> {
        let forget = message.payload["forget"].as_bool().unwrap_or_default();
        self.spelling.learn(text(message, "word")?, forget)?;
        self.store.set_value(OWN_WORDS, &json!(self.spelling.own))
    }

    /// Looks up the words that nobody has looked up before.
    pub(crate) fn check_words(
        &mut self,
        language: Language,
        words: impl IntoIterator<Item = String>,
    ) {
        let Some(speller) = &self.spelling.speller else { return };
        if self.spelling.known.len() > MOST_WORDS {
            self.spelling.known.clear();
        }
        let code = language.code();
        let mut new = Vec::new();
        for word in words {
            self.spelling.known.entry((code, word.clone())).or_insert_with(|| {
                new.push(word);
                None
            });
        }
        if !new.is_empty() {
            let check = speller.check.clone();
            self.jobs.spawn(
                move || check(language, &new).map(|wrong| (new, wrong)),
                move |result| {
                    let result = result.unwrap_or_else(|reason| Err(OsError::Invalid(reason)));
                    JobResult::WordsChecked { language, result }
                },
            );
        }
    }

    /// Looks for what somebody could have meant. That can take a while, so it is only for the word where they are.
    pub(crate) fn suggest_for(&mut self, language: Language, word: &str) {
        let Some(speller) = &self.spelling.speller else { return };
        let known = (language.code(), word.to_string());
        if self.spelling.suggestions.contains_key(&known) {
            return;
        }
        self.spelling.suggestions.insert(known, None);
        let (suggest, word) = (speller.suggest.clone(), word.to_string());
        let asked = word.clone();
        self.jobs.spawn(
            move || suggest(language, &asked),
            move |result| {
                // Then there are none, and the word is wrong all the same.
                let suggestions = result.unwrap_or_else(|_| Ok(Vec::new())).unwrap_or_default();
                JobResult::Suggested { language, word, suggestions }
            },
        );
    }

    /// Which words of `result` are wrong: all that were looked up, and those of them.
    pub(crate) fn words_checked(
        &mut self,
        language: Language,
        result: Result<(Vec<String>, Vec<String>), OsError>,
    ) {
        self.version += 1;
        let code = language.code();
        match result {
            Ok((all, wrong)) => {
                let wrong: HashSet<String> = wrong.into_iter().collect();
                let all = all.into_iter().map(|word| {
                    let is_wrong = wrong.contains(&word);
                    ((code, word), Some(is_wrong))
                });
                self.spelling.known.extend(all);
            }
            Err(error) => {
                self.spelling.known.retain(|(of, _), _| *of != code);
                if self.spelling.broken.insert(code) {
                    self.show_error("", error.to_string());
                }
            }
        }
    }

    pub(crate) fn suggested(&mut self, language: Language, word: String, found: Vec<String>) {
        self.version += 1;
        self.spelling.suggestions.insert((language.code(), word), Some(found));
    }

    /// What [`Command::Dictionary`] tells about a language, or the work that gets its dictionary.
    pub(crate) fn dictionary(&mut self, request: Request, language: Option<Language>, get: bool) {
        let language = language.unwrap_or_else(os_core::language::spoken);
        let Some(speller) = self.spelling.speller.clone().filter(|_| get) else {
            let outcome = dictionary_outcome(language, self.spelling.about(language));
            return self.finish(request, Ok(outcome));
        };
        self.spelling.broken.remove(language.code());
        self.run_in_background(request, move || {
            if !(speller.about)(language).is_here {
                (speller.get)(language)?;
            }
            Ok(dictionary_outcome(language, Some((speller.about)(language))))
        });
    }
}

/// `about` is `None` where nobody has dictionaries, as in the trial of an app.
pub(crate) fn dictionary_outcome(language: Language, about: Option<Dictionary>) -> Outcome {
    let nothing = || json!({ "language": language, "name": language.name(), "is_here": false });
    let payload = about.map_or_else(nothing, |about| json!(about));
    Outcome { msg_type: "dictionary", payload, ..Outcome::default() }
}

/// The question about a download, and what the person has to know about it.
pub(crate) fn dictionary_question(command: &Command, spelling: &Spelling) -> (String, String) {
    let Command::Dictionary { language, .. } = command else { return Default::default() };
    let language = language.unwrap_or_else(os_core::language::spoken);
    let what = tr_with("download the dictionary for {language}", &[("language", &language.name())]);
    let detail = spelling.about(language).map(|about| {
        tr_with(
            "{size} KB from {site}, licence {licence}",
            &[("size", &about.kilobytes), ("site", &about.site), ("licence", &about.licence)],
        )
    });
    (what, detail.unwrap_or_else(|| tr("This SalmOS has no dictionaries").into()))
}
