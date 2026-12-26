//! Finds every text in the code that is marked for translation, and compares it with the files of the
//! languages.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use super::*;

/// What stands before a text that has translations, in Rust and in Lua.
const MARKS: [&str; 3] = ["tr(\"", "tr_with(\"", "to_translate(\""];

fn sources(folder: &Path, found: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        if path.is_dir() {
            if !["tests", "target"].contains(&name.as_str()) {
                sources(&path, found);
            }
        } else if (name.ends_with(".rs") || name.ends_with(".lua")) && name != "tests.rs" {
            found.push(path);
        }
    }
}

/// The marked texts in some code. A line break after a backslash is no part of the text.
fn marked(code: &str) -> BTreeSet<String> {
    let code = code.split("#[cfg(test)]\nmod tests {").next().unwrap_or_default();
    let is_code = |line: &&str| !["//", "--"].iter().any(|it| line.trim_start().starts_with(it));
    let code: String = code.lines().filter(is_code).flat_map(|line| [line.trim(), "\n"]).collect();
    // rustfmt puts a long text in the line below.
    let code = code.replace("(\n", "(");
    let mut texts = BTreeSet::new();
    for mark in MARKS {
        for (start, _) in code.match_indices(mark) {
            let is_whole = code[..start].chars().last().is_none_or(|it| !it.is_alphanumeric());
            if !is_whole || code[..start].ends_with('_') {
                continue;
            }
            let mut text = String::new();
            let mut letters = code[start + mark.len()..].chars();
            loop {
                match letters.next().unwrap() {
                    '"' => break,
                    '\\' => match letters.next().unwrap() {
                        '\n' => {}
                        'n' => text.push('\n'),
                        letter => text.push(letter),
                    },
                    letter => text.push(letter),
                }
            }
            texts.insert(text);
        }
    }
    texts
}

/// The names in `{}`.
fn values(text: &str) -> BTreeSet<&str> {
    text.split('{').skip(1).filter_map(|part| Some(part.split_once('}')?.0)).collect()
}

#[test]
fn every_language_has_every_text() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut files = Vec::new();
    for folder in ["crates", "apps"] {
        sources(&root.join(folder), &mut files);
    }
    let texts: BTreeSet<String> = files
        .iter()
        .flat_map(|file| marked(&fs::read_to_string(file).unwrap().replace("\r\n", "\n")))
        .collect();
    assert!(texts.contains("Undo the last change, in any app"));

    let mut problems = Vec::new();
    for language in Language::ALL.into_iter().skip(1) {
        let words: BTreeMap<String, String> = serde_json::from_str(language.file()).unwrap();
        let file = format!("languages/{}.json", language.code());
        for text in &texts {
            match words.get(text) {
                None => problems.push(format!("{file} misses {text:?}")),
                Some(words) if words.is_empty() || values(words) != values(text) => {
                    problems.push(format!("{file} needs the same values as in {text:?}"));
                }
                _ => {}
            }
        }
        let unused = words.keys().filter(|text| !texts.contains(*text));
        problems.extend(unused.map(|text| format!("{file} has {text:?}, which nobody uses")));
    }
    assert!(problems.is_empty(), "{} problems:\n{}", problems.len(), problems.join("\n"));
}

#[test]
fn a_locale_has_a_language() {
    for (locale, language) in [
        ("es_ES.UTF-8", Language::Spanish),
        ("pt-BR", Language::Portuguese),
        ("gl", Language::Galician),
        ("DE_at", Language::German),
        ("C.UTF-8", Language::English),
        ("ja_JP", Language::English),
        ("", Language::English),
    ] {
        assert_eq!(Language::of_locale(locale), language, "{locale}");
    }
    for language in Language::ALL {
        assert_eq!(serde_json::json!(language), language.code());
    }
}

#[test]
fn values_go_into_their_places_and_nowhere_else() {
    let filled = fill("{b} and {a}, {c} {", &[("a", &"{b}"), ("b", &2)]);
    assert_eq!(filled, "2 and {b}, {c} {");
}

#[test]
fn what_a_text_is_about_stays_hidden() {
    assert_eq!(tr("key|Shift"), "Shift");
    speak(Language::German);
    assert_eq!(tr("key|Shift"), "Umschalt");
}
