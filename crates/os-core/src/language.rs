//! The languages of SalmOS. The code has every text in English, and `languages/` has a file for each
//! other language, from the English text to the translated one.
//!
//! - [`tr`] translates a text, and [`tr_with`] one with values in it.
//! - [`to_translate`] marks a text in a constant, for a `tr` where it is shown.
//! - Texts for models, for developers and in the log stay in English.
//!
//! A test finds every text that is marked like this, and fails when a language has no words for it.

#[cfg(test)]
mod tests;

use std::cell::Cell;
use std::collections::HashMap;
use std::fmt::Display;
use std::sync::OnceLock;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Language {
    #[default]
    #[serde(rename = "en")]
    English,
    #[serde(rename = "es")]
    Spanish,
    #[serde(rename = "fr")]
    French,
    #[serde(rename = "it")]
    Italian,
    #[serde(rename = "de")]
    German,
    #[serde(rename = "pt")]
    Portuguese,
    #[serde(rename = "gl")]
    Galician,
}

impl Language {
    pub const ALL: [Language; 7] = {
        use Language::*;
        [English, Spanish, French, Italian, German, Portuguese, Galician]
    };

    pub fn is_default(&self) -> bool {
        *self == Language::default()
    }

    /// As its speakers write it, so that they find it in any language.
    pub fn name(self) -> &'static str {
        match self {
            Language::English => "English",
            Language::Spanish => "Español",
            Language::French => "Français",
            Language::Italian => "Italiano",
            Language::German => "Deutsch",
            Language::Portuguese => "Português",
            Language::Galician => "Galego",
        }
    }

    pub fn code(self) -> &'static str {
        match self {
            Language::English => "en",
            Language::Spanish => "es",
            Language::French => "fr",
            Language::Italian => "it",
            Language::German => "de",
            Language::Portuguese => "pt",
            Language::Galician => "gl",
        }
    }

    /// The language of a locale such as `es_ES.UTF-8` or `pt-BR`. English for all that SalmOS doesn't
    /// speak.
    pub fn of_locale(locale: &str) -> Language {
        let code = locale.split(['-', '_', '.', '@']).next().unwrap_or_default().to_lowercase();
        Self::ALL.into_iter().find(|language| language.code() == code).unwrap_or_default()
    }

    fn file(self) -> &'static str {
        match self {
            Language::English => "{}",
            Language::Spanish => include_str!("../languages/es.json"),
            Language::French => include_str!("../languages/fr.json"),
            Language::Italian => include_str!("../languages/it.json"),
            Language::German => include_str!("../languages/de.json"),
            Language::Portuguese => include_str!("../languages/pt.json"),
            Language::Galician => include_str!("../languages/gl.json"),
        }
    }

    /// Read once, when somebody needs it.
    fn words(self) -> &'static HashMap<String, String> {
        static WORDS: [OnceLock<HashMap<String, String>>; Language::ALL.len()] =
            [const { OnceLock::new() }; Language::ALL.len()];
        // A test reads all files, so this can't fail in a program that was tested.
        WORDS[self as usize].get_or_init(|| serde_json::from_str(self.file()).unwrap_or_default())
    }
}

thread_local! {
    // For each thread, so that tests can speak different languages at the same time.
    static SPOKEN: Cell<Language> = const { Cell::new(Language::English) };
}

/// From now on, this thread translates into `language`.
pub fn speak(language: Language) {
    SPOKEN.set(language);
}

/// The language of this thread.
pub fn spoken() -> Language {
    SPOKEN.get()
}

/// The text in the language of this thread. When one English text needs two translations, it begins with
/// what it is about and a `|`, which nobody sees: `key|Up`.
pub fn tr(english: &'static str) -> &'static str {
    translation(english).unwrap_or_else(|| english.split_once('|').map_or(english, |(_, it)| it))
}

/// The same for a text that is only known while SalmOS runs, if there is a translation.
pub fn translation(english: &str) -> Option<&'static str> {
    spoken().words().get(english).map(String::as_str)
}

/// The text with values in it: `tr_with("Remove {name}", &[("name", &name)])`.
pub fn tr_with(english: &'static str, values: &[(&str, &dyn Display)]) -> String {
    fill(tr(english), values)
}

/// Puts the values into their places. What is in a value stays as it is.
pub fn fill(text: &str, values: &[(&str, &dyn Display)]) -> String {
    let mut filled = String::new();
    let mut rest = text;
    while let Some((before, after)) = rest.split_once('{') {
        filled += before;
        let known = after.split_once('}').and_then(|(name, after)| {
            let value = values.iter().find(|(known, _)| *known == name)?;
            Some((value.1, after))
        });
        rest = match known {
            Some((value, after)) => {
                filled += &value.to_string();
                after
            }
            None => {
                filled.push('{');
                after
            }
        };
    }
    filled + rest
}

/// Marks a text in a constant. Whoever shows it translates it with [`tr`].
pub const fn to_translate(english: &'static str) -> &'static str {
    english
}
