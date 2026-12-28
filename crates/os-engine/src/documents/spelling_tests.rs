//! Which words are marked, for whom, and what the person can do about them. The dictionary of these tests knows few
//! words.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use os_core::{
    Actor, Command, Dictionary, Language, MarkLook, OsError, Seen, Selection, Speller, Spot,
};
use serde_json::{Value, json};

use super::tests::step;
use crate::harness::agent;
use crate::runtime::test_app::TestDesk;
use crate::spelling::Spelling;

const KNOWN: [&str; 8] = ["the", "The", "cat", "sat", "on", "a", "mat", "is"];

/// It has English, and `is_there` says whether it has German. It writes down what it is asked.
fn speller(is_there: bool, asked: Arc<Mutex<Vec<String>>>) -> Speller {
    let german = Arc::new(AtomicBool::new(is_there));
    let kept = german.clone();
    let suggested = asked.clone();
    Speller {
        about: Arc::new(move |language| Dictionary {
            language,
            name: language.name().into(),
            is_here: language == Language::English || german.load(Ordering::SeqCst),
            kilobytes: 342,
            licence: "GPL-3.0".into(),
            site: "a.example".into(),
        }),
        get: Arc::new(move |_| {
            kept.store(true, Ordering::SeqCst);
            Ok(())
        }),
        check: Arc::new(move |language, words| {
            if language == Language::French {
                return Err(OsError::File("no French here".into()));
            }
            asked.lock().unwrap().extend(words.iter().cloned());
            Ok(words.iter().filter(|word| !KNOWN.contains(&word.as_str())).cloned().collect())
        }),
        suggest: Arc::new(move |_, word| {
            suggested.lock().unwrap().push(format!("{word}?"));
            Ok(vec!["cat".into(), "mat".into()])
        }),
    }
}

fn desk(path: &str, text: &str) -> (TestDesk, Arc<Mutex<Vec<String>>>) {
    let asked = Arc::new(Mutex::new(Vec::new()));
    let mut desk = TestDesk::new();
    desk.os.spelling = Spelling::new(Some(speller(false, asked.clone())));
    desk.write(path, text);
    desk.open("one");
    desk.person("one", "show", json!({ "path": path, "spelling": "en" }));
    desk.waits();
    (desk, asked)
}

impl TestDesk {
    fn goes_to(&mut self, line: usize, letter: usize) {
        let selection = Selection::caret(Spot { line, letter });
        let look = json!({ "id": "doc", "first": 0, "count": 100, "selection": selection });
        self.person("one", "os.look", look);
        self.waits();
    }

    fn writes(&mut self, old: &str, new: &str) {
        let letter = new.chars().count();
        let version = self.seen("one").version;
        let typed = json!({ "id": "doc", "version": version, "steps": [step(0, &[old], &[new])],
            "selection": Selection::caret(Spot { line: 0, letter }) });
        self.person("one", "os.edit", typed);
        self.waits();
    }
}

fn wrong(seen: &Seen) -> Vec<String> {
    let marks = seen.lines.iter().zip(&seen.colors);
    let words = marks.flat_map(|(line, marks)| {
        let marks = marks.iter().filter(|mark| mark.look == MarkLook::Problem);
        marks.map(|it| line.text.chars().skip(it.from).take(it.to - it.from).collect())
    });
    words.collect()
}

#[test]
fn wrong_words_are_marked_and_each_is_looked_up_once() {
    let (mut desk, asked) = desk("a.txt", "The cta sat\non the mta");
    assert_eq!(wrong(&desk.seen("one")), ["cta", "mta"]);
    let first = asked.lock().unwrap().len();
    desk.writes("The cta sat", "The cta sat on the cat");
    assert_eq!(asked.lock().unwrap()[first..], ["cat"]);
    // The agent hears of them too.
    let tools = desk.os.inspect("one").unwrap()["widgets"].to_string();
    assert!(tools.contains(r#""spelled_wrong":["cta","mta"]"#), "{tools}");
}

#[test]
fn a_document_without_a_language_and_code_have_no_mistakes() {
    let (mut desk, asked) = desk("a.md", "The cta\n```\nmta\n```\n`tac` is");
    desk.person("one", "show", json!({ "path": "a.md", "spelling": "en", "look": "page" }));
    assert_eq!(wrong(&desk.seen("one")), ["cta"]);
    let widgets = desk.os.inspect("one").unwrap()["widgets"].to_string();
    assert!(widgets.contains(r#""spelled_wrong":["cta"]"#), "{widgets}");
    desk.person("one", "show", json!({ "path": "a.md" }));
    desk.waits();
    assert_eq!(wrong(&desk.seen("one")), [""; 0]);
    assert!(!asked.lock().unwrap().is_empty());
}

#[test]
fn a_word_is_not_wrong_while_somebody_writes_it() {
    let (mut desk, asked) = desk("a.txt", "The");
    desk.writes("The", "The ct");
    assert_eq!((wrong(&desk.seen("one")), desk.seen("one").word), (vec![], None));
    // The widget says where it is after each letter.
    desk.goes_to(0, 6);
    assert_eq!(wrong(&desk.seen("one")), [""; 0]);
    desk.writes("The ct", "The ct ");
    assert_eq!(wrong(&desk.seen("one")), ["ct"]);
    assert!(!asked.lock().unwrap().contains(&"ct?".to_string()));
}

#[test]
fn a_wrong_word_where_the_person_goes_has_suggestions() {
    let (mut desk, asked) = desk("a.txt", "The cta sat");
    desk.goes_to(0, 5);
    let word = desk.seen("one").word.unwrap();
    assert_eq!((word.from, word.to, &*word.word), (Spot { line: 0, letter: 4 }, 7, "cta"));
    assert_eq!(word.suggestions.unwrap(), ["cat", "mat"]);
    desk.goes_to(0, 1);
    assert_eq!(desk.seen("one").word, None);
    desk.goes_to(0, 6);
    let asked = asked.lock().unwrap();
    assert_eq!(asked.iter().filter(|it| *it == "cta?").count(), 1);
}

#[test]
fn only_the_person_says_which_words_are_right() {
    let (mut desk, _) = desk("a.txt", "Cta cta");
    let learn = |forget: bool| json!({ "word": "cta", "forget": forget });
    for actor in [agent(), Actor::System, Actor::Remote("ana".into())] {
        assert!(desk.send(actor, "one", "os.learn_word", learn(false)).is_err());
    }
    assert!(desk.send(Actor::Human, "one", "os.learn_word", json!({ "word": "a b" })).is_err());
    desk.person("one", "os.learn_word", learn(false));
    assert_eq!(wrong(&desk.seen("one")), [""; 0]);
    // They can change their mind where the word is.
    desk.goes_to(0, 5);
    assert!(desk.seen("one").word.unwrap().is_own);
    desk.os.load_own_words().unwrap();
    assert_eq!(wrong(&desk.seen("one")), [""; 0]);
    desk.person("one", "os.learn_word", learn(true));
    assert_eq!(wrong(&desk.seen("one")), ["Cta", "cta"]);
}

#[test]
fn a_dictionary_is_only_downloaded_when_the_person_wants_it() {
    let (mut desk, _) = desk("a.txt", "The cta");
    let command = |get| Command::Dictionary { language: Some(Language::German), get };
    desk.run("one", command(false));
    let (name, about) = desk.result("one");
    assert_eq!(
        (name.as_str(), &about["is_here"], &about["name"]),
        ("dictionary", &json!(false), &json!("Deutsch"))
    );
    desk.person("one", "show", json!({ "path": "a.txt", "spelling": "de" }));
    desk.waits();
    assert_eq!(wrong(&desk.seen("one")), [""; 0]);

    // Nobody else gets it without a question, which says all about it.
    let run = json!({ "commands": [command(true)] });
    desk.send(agent(), "one", "run", run).unwrap();
    let question = json!(desk.os.desktop().questions).to_string();
    let parts = ["download the dictionary for Deutsch", "342 KB from a.example, licence GPL-3.0"];
    assert!(parts.iter().all(|part| question.contains(part)), "{question}");
    desk.waits();
    assert_eq!(wrong(&desk.seen("one")), [""; 0]);

    desk.run("one", command(true));
    desk.waits();
    assert_eq!(desk.result("one").1["is_here"], true);
    assert_eq!(wrong(&desk.seen("one")), ["cta"]);
}

#[test]
fn without_a_language_it_is_that_of_the_person() {
    let (mut desk, _) = desk("a.txt", "The");
    desk.person("desktop", "os.setting", json!({ "key": "language", "value": "de" }));
    desk.run("one", Command::Dictionary { language: None, get: false });
    assert_eq!(desk.result("one").1["language"], "de");
    desk.os.spelling = Spelling::default();
    desk.run("one", Command::Dictionary { language: None, get: true });
    let nothing: Value = json!({ "language": "de", "name": "Deutsch", "is_here": false });
    assert_eq!(desk.result("one").1, nothing);
}
