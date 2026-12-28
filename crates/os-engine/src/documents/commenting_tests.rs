//! Comments of a file that says its looks itself: who writes them, where they go, and what everybody sees of them.

use os_core::MarkLook;
use os_core::document::Comment;
use serde_json::{Value, json};

use super::commenting::in_text;
use super::tests::step;
use crate::harness::agent;
use crate::runtime::test_app::TestDesk;

impl TestDesk {
    fn selects(&mut self, from: (usize, usize), to: (usize, usize)) {
        let spot = |(line, letter)| json!({ "line": line, "letter": letter });
        let selection = json!({ "from": spot(from), "to": spot(to) });
        let look = json!({ "id": "doc", "first": 0, "count": 9, "selection": selection });
        self.person("one", "os.look", look);
    }

    /// The answer to a change of the comments.
    fn comments(&mut self, change: Value) -> (String, Value) {
        self.edits(json!({ "comment": change }));
        self.result("one")
    }

    /// `from-to: who: text / …` for each one that shows.
    fn margin(&mut self) -> Vec<String> {
        let lines = self.seen("one").lines;
        let all = lines.iter().flat_map(|line| &line.comments);
        let words = |it: &Comment| {
            let done = if it.is_done { " (done)" } else { "" };
            format!("{}-{}: {}{done}", it.from, it.to, it.in_words())
        };
        all.map(words).collect()
    }
}

#[test]
fn a_comment_is_written_answered_resolved_and_removed() {
    let mut desk = TestDesk::with_toy("red|a trip of ten days\nblue|the end\n");
    let who = desk.os.person_name();
    let add = json!({ "change": "add", "text": " Why ten? \n", "words": "ten days" });
    let (kind, done) = desk.comments(add);
    assert_eq!((kind.as_str(), &done["id"]), ("document_commented", &json!(1_000_000)));
    assert_eq!(done["selection"]["from"], json!({ "line": 0, "letter": 10 }));
    assert_eq!(desk.margin(), [format!("10-18: {who}: Why ten?")]);
    let marks = &desk.seen("one").colors[0];
    assert!(marks.iter().any(|it| (it.from, it.to, it.look) == (10, 18, MarkLook::Commented)));

    let (_, done) = desk.comments(json!({ "change": "answer", "id": 1_000_000, "text": "So!" }));
    assert_eq!(done["id"], 1_000_000);
    desk.comments(json!({ "change": "resolve", "id": 1_000_000 }));
    assert_eq!(desk.margin(), [format!("10-18: {who}: Why ten? / {who}: So! (done)")]);
    assert!(desk.seen("one").colors.iter().flatten().all(|it| it.look != MarkLook::Commented));

    // The answer goes alone, and the comment with all that is left.
    desk.comments(json!({ "change": "remove", "id": 1_000_001 }));
    desk.comments(json!({ "change": "resolve", "id": 1_000_000, "done": false }));
    assert_eq!(desk.margin(), [format!("10-18: {who}: Why ten?")]);
    let (kind, done) = desk.comments(json!({ "change": "remove", "id": 1_000_000 }));
    assert_eq!((kind.as_str(), &done["selection"]), ("document_commented", &Value::Null));
    assert!(desk.margin().is_empty());
    desk.undo();
    assert_eq!(desk.margin(), [format!("10-18: {who}: Why ten?")]);
}

#[test]
fn without_words_it_is_about_what_the_person_has_selected() {
    let mut desk = TestDesk::with_toy("red|one two\nrow|a b/c d\nblue|\n");
    let mut place = |from, to| {
        desk.selects(from, to);
        let (_, done) = desk.comments(json!({ "change": "add", "text": "x" }));
        let end = |name: &str| {
            let spot = &done["selection"][name];
            (spot["line"].as_u64().unwrap(), spot["letter"].as_u64().unwrap())
        };
        (end("from"), end("to"))
    };
    assert_eq!(place((0, 0), (0, 3)), ((0, 0), (0, 3)));
    // Only the caret: the word there, or the place.
    assert_eq!(place((0, 5), (0, 5)), ((0, 4), (0, 7)));
    assert_eq!(place((2, 0), (2, 0)), ((2, 0), (2, 0)));
    // The last cell of several, and the line above a caret that is at the start of the next one.
    assert_eq!(place((1, 0), (1, 7)), ((1, 4), (1, 7)));
    assert_eq!(place((0, 0), (1, 0)), ((0, 0), (0, 7)));
}

#[test]
fn the_text_moves_below_a_comment_and_copies_of_it_have_none() {
    let mut desk = TestDesk::with_toy("red|a trip\nblue|b\n");
    let who = desk.os.person_name();
    desk.comments(json!({ "change": "add", "text": "x", "words": "trip" }));
    desk.types(step(0, &["a trip"], &["a long trip"]));
    assert_eq!(desk.margin(), [format!("7-11: {who}: x")]);
    let line = desk.seen("one").lines[0].clone();
    let copy = os_core::Line { origin: None, ..line };
    desk.edits(json!({ "steps": [{ "step": "lines", "at": 2, "old": [], "new": [copy] }] }));
    assert_eq!(desk.text("one"), "a long trip\nb\na long trip");
    assert_eq!(desk.margin(), [format!("7-11: {who}: x")]);
}

#[test]
fn an_agent_reads_them_and_writes_under_its_own_name() {
    let mut desk = TestDesk::with_toy("red|a trip\n");
    let who = desk.os.person_name();
    desk.comments(json!({ "change": "add", "text": "Where to?", "words": "trip" }));
    let said = in_text(&desk.seen("one").lines);
    let wanted = format!("[comment 1000000, line 1, on “trip”] {who}: Where to?");
    assert!(said.ends_with(&wanted), "{said}");

    let change = json!({ "change": "answer", "id": 1_000_000, "text": "To Rome" });
    let command = json!({ "cmd": "edit_document", "path": "a.toy", "comment": change });
    desk.send(agent(), "one", "run", json!({ "commands": [command] })).unwrap();
    // The question shows what it would write.
    let (id, ..) = desk.question().unwrap();
    let questions = serde_json::to_string(&desk.os.desktop().questions).unwrap();
    assert!(questions.contains("Agent: To Rome"), "{questions}");
    desk.person("desktop", "os.permit", json!({ "arg": id }));
    assert_eq!(desk.margin(), [format!("2-6: {who}: Where to? / Agent: To Rome")]);
}

#[test]
fn it_says_why_there_can_be_no_comment() {
    let error = |desk: &mut TestDesk, change: Value| {
        let (kind, payload) = desk.comments(change);
        assert_eq!(kind, "effect_failed");
        payload["error"].as_str().unwrap().to_string()
    };
    let mut desk = TestDesk::with_toy("red|a trip\n");
    let add = |text: &str, words: &str| json!({ "change": "add", "text": text, "words": words });
    assert!(error(&mut desk, add("  \n", "trip")).ends_with("a comment needs some words"));
    assert!(error(&mut desk, add("x", "ship")).ends_with("“ship” is not in a.toy"));
    let gone = json!({ "change": "answer", "id": 7, "text": "x" });
    assert!(error(&mut desk, gone).ends_with("this comment is not there any more"));
    let mut desk = TestDesk::with_document("a.toy", "locked|one\n");
    desk.settles();
    assert!(error(&mut desk, add("x", "one")).ends_with("it has a password"));
    let mut desk = TestDesk::with_document("a.txt", "one");
    let change = json!({ "cmd": "edit_document", "path": "a.txt", "comment": add("x", "one") });
    desk.run("one", serde_json::from_value(change).unwrap());
    let refused = desk.result("one").1["error"].to_string();
    assert!(refused.contains("only a Word file can have comments"), "{refused}");
}
