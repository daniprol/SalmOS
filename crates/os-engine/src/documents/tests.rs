//! Documents as people, apps and agents use them. A test turns the clock itself, so nothing waits.

use std::fs;

use os_core::{Actor, Capability, Command, Line, Replace, Seen, Selection, Step, UiNode};
use serde_json::{Value, json};

use crate::runtime::test_app::{SharedStore, TestDesk};

pub(super) fn step(at: usize, old: &[&str], new: &[&str]) -> Step {
    let lines = |texts: &[&str]| texts.iter().map(|text| Line::from(*text)).collect();
    Step::Lines { at, old: lines(old), new: lines(new) }
}

impl TestDesk {
    /// A desktop where the window `one` shows a file.
    pub(super) fn with_document(path: &str, text: &str) -> Self {
        let mut desk = TestDesk::new();
        desk.write(path, text);
        desk.open("one");
        desk.person("one", "show", json!({ "path": path }));
        desk
    }

    pub(super) fn seen(&mut self, window: &str) -> Seen {
        let mut found = None;
        self.window(window).each(&mut |node| {
            if let UiNode::Document { seen, .. } = node {
                found = seen.take();
            }
        });
        *found.unwrap()
    }

    /// What is on the screen.
    pub(super) fn text(&mut self, window: &str) -> String {
        let lines = self.seen(window).lines;
        lines.iter().map(|line| line.text.as_str()).collect::<Vec<_>>().join("\n")
    }

    fn types_as(&mut self, actor: Actor, step: Step) {
        let version = self.seen("one").version;
        let payload = json!({ "id": "doc", "version": version, "steps": [step] });
        self.send(actor, "one", "os.edit", payload).unwrap();
    }

    pub(super) fn types(&mut self, step: Step) {
        self.types_as(Actor::Human, step);
    }

    pub(super) fn passes(&mut self, ms: u64) {
        self.now.set(self.now.get() + ms);
        self.os.tick();
    }

    pub(super) fn undo(&mut self) {
        self.person("desktop", "os.undo", Value::Null);
    }

    fn redo(&mut self) {
        self.person("desktop", "os.redo", Value::Null);
    }

    pub(super) fn labels(&self) -> Vec<String> {
        self.os.history.infos().iter().map(|change| change.label.clone()).collect()
    }
}

#[test]
fn what_somebody_types_is_saved_after_a_pause() {
    let mut desk = TestDesk::with_document("a.txt", "one\ntwo\n");
    assert_eq!(desk.text("one"), "one\ntwo\n");
    desk.types(step(1, &["two"], &["two!"]));
    assert_eq!(desk.text("one"), "one\ntwo!\n");
    assert_eq!(desk.read("a.txt").unwrap(), "one\ntwo\n");
    desk.passes(500);
    assert_eq!(desk.read("a.txt").unwrap(), "one\ntwo\n");
    assert_eq!(desk.result("one").1["saved"], false);
    desk.passes(600);
    assert_eq!(desk.read("a.txt").unwrap(), "one\ntwo!\n");
    assert_eq!(desk.result("one").1["saved"], true);
}

#[test]
fn typing_without_a_pause_is_one_step_of_undo() {
    let mut desk = TestDesk::with_document("a.txt", "x");
    let before = desk.labels().len();
    for (old, new) in [("x", "xa"), ("xa", "xab"), ("xab", "xabc")] {
        desk.types(step(0, &[old], &[new]));
        desk.passes(300);
    }
    desk.passes(5000);
    desk.types(step(0, &["xabc"], &["xabcd"]));
    assert_eq!(desk.labels().len(), before + 2);
    assert_eq!(desk.labels().last().unwrap(), "Edited a.txt");
    desk.undo();
    assert_eq!(desk.text("one"), "xabc");
    desk.undo();
    assert_eq!((desk.text("one").as_str(), desk.read("a.txt").as_deref()), ("x", Some("x")));
    desk.redo();
    assert_eq!(desk.read("a.txt").unwrap(), "xabc");
}

#[test]
fn whoever_looks_at_the_file_gets_what_was_typed_just_now() {
    let mut desk = TestDesk::with_document("a.txt", "x");
    desk.open("two");
    desk.types(step(0, &["x"], &["typed"]));
    desk.run("two", Command::ReadFile { path: "a.txt".into(), lines: None });
    assert_eq!(desk.result("two").1["content"], "typed");
}

#[test]
fn a_file_that_an_app_writes_is_new_on_the_screen_too() {
    let mut desk = TestDesk::with_document("a.txt", "a\nb");
    desk.open("two");
    desk.types(step(0, &["a"], &["typed"]));
    let version = desk.seen("one").version;
    desk.run("two", Command::WriteFile { path: "a.txt".into(), content: "typed\nb\nc".into() });
    assert_eq!(desk.text("one"), "typed\nb\nc");
    assert!(desk.seen("one").version > version);
    assert_eq!(desk.result("one").1["lines"], 3);
    // Whoever still saw the version before it types in the right line.
    let payload = json!({ "id": "doc", "version": version, "steps": [step(1, &["b"], &["B"])] });
    desk.person("one", "os.edit", payload);
    assert_eq!(desk.text("one"), "typed\nB\nc");
}

#[test]
fn another_program_never_loses_what_it_wrote_and_nobody_what_they_typed() {
    let mut desk = TestDesk::with_document("a.txt", "a\nb");
    desk.types(step(1, &["b"], &["typed"]));
    desk.write("a.txt", "a\nfrom elsewhere");
    desk.passes(1100);
    assert_eq!(desk.read("a.txt").unwrap(), "a\ntyped");
    assert_eq!(desk.labels().last().unwrap(), "Kept what was typed in a.txt");
    desk.undo();
    assert_eq!(desk.read("a.txt").unwrap(), "a\nfrom elsewhere");
    desk.redo();
    assert_eq!(desk.text("one"), "a\ntyped");
}

#[test]
fn an_app_changes_only_what_it_has_open() {
    let mut desk = TestDesk::with_document("a.txt", "a\nb");
    desk.open("two");
    let steps = vec![step(1, &["b"], &["B"])];
    let edit = || Command::EditDocument {
        path: "a.txt".into(),
        steps: steps.clone(),
        replace: None,
        table: Vec::new(),
        take_back: None,
        style: None,
        comment: None,
        seen: None,
    };
    desk.run("two", edit());
    assert_eq!(desk.result("two").0, "effect_failed");
    assert_eq!(desk.read("a.txt").unwrap(), "a\nb");
    desk.run("one", edit());
    assert_eq!(desk.read("a.txt").unwrap(), "a\nB", "nobody typed, so it is saved at once");
    desk.run("one", edit());
    assert_eq!(desk.result("one").0, "effect_failed", "the line is not there any more");
}

#[test]
fn code_of_an_agent_asks_before_it_changes_a_document() {
    let mut desk = TestDesk::with_document("a.txt", "a");
    let patch = json!({ "type": "text", "content": "patched" }).to_string();
    desk.os.patch_app(Actor::Agent("agent".into()), "one", &patch).unwrap();
    let steps = vec![step(0, &["a"], &["b"])];
    desk.run(
        "one",
        Command::EditDocument {
            path: "a.txt".into(),
            steps,
            replace: None,
            table: Vec::new(),
            take_back: None,
            style: None,
            comment: None,
            seen: None,
        },
    );
    let (id, _, action) = desk.question().unwrap();
    assert!(action.contains("change a.txt"), "{action}");
    assert_eq!(desk.read("a.txt").unwrap(), "a");
    desk.person("desktop", "os.permit", json!({ "arg": id }));
    assert_eq!(desk.read("a.txt").unwrap(), "b");
}

#[test]
fn a_window_that_comes_back_has_its_document() {
    let store = SharedStore::default();
    let mut desk = TestDesk::with_store(Box::new(store.clone()));
    desk.write("a.txt", "a");
    desk.open("one");
    desk.person("one", "show", json!({ "path": "a.txt" }));
    desk.person("one", "os.close", Value::Null);
    desk.undo();
    assert_eq!(desk.text("one"), "a");
    desk.types(step(0, &["a"], &["b"]));

    // After a start, too.
    drop(desk);
    let mut desk = TestDesk::with_store(Box::new(store));
    assert!(desk.seen("one").problem.contains("a.txt"), "this desktop has another folder");
    desk.write("a.txt", "a");
    desk.os.files_changed();
    desk.passes(100);
    assert_eq!(desk.text("one"), "a");
}

#[test]
fn a_long_file_is_there_in_parts() {
    let lines: Vec<String> =
        (0..60_000).map(|line| format!("the line {line}, with words")).collect();
    let mut desk = TestDesk::with_document("long.txt", &lines.join("\n"));
    let seen = desk.seen("one");
    assert_eq!((seen.first, seen.lines.len(), seen.total), (0, 1000, 60_000));
    let caret = json!({ "from": { "line": 50_010 }, "to": { "line": 50_010 } });
    let look = json!({ "id": "doc", "first": 50_000, "count": 100, "selection": caret });
    desk.person("one", "os.look", look);
    let seen = desk.seen("one");
    assert_eq!((seen.first, seen.lines.len()), (50_000, 100));
    assert_eq!(seen.lines[0].text, "the line 50000, with words");
    assert_eq!(desk.result("one").1["selection"]["to"]["line"], 50_010);
    // The file has more than a megabyte, so it can only be read in parts.
    let read = |lines| Command::ReadFile { path: "long.txt".into(), lines };
    desk.run("one", read(None));
    assert_eq!(desk.result("one").0, "effect_failed");
    desk.run("one", read(Some([2, 3])));
    let read = desk.result("one").1;
    assert_eq!(read["content"], "the line 1, with words\nthe line 2, with words");
    assert_eq!((&read["lines"], &read["total"]), (&json!([2, 3]), &json!(60_000)));
}

#[test]
fn a_selection_can_have_lines_that_the_screen_does_not_have() {
    let lines: Vec<String> = (0..5000).map(|line| line.to_string()).collect();
    let mut desk = TestDesk::with_document("long.txt", &lines.join("\n"));
    let selection =
        json!({ "from": { "line": 1, "letter": 0 }, "to": { "line": 4999, "letter": 2 } });
    let copy = json!({ "id": "doc", "selection": selection });
    desk.person("one", "os.copy_lines", copy.clone());
    let copied = desk.os.text_to_copy().unwrap();
    assert!(copied.starts_with("1\n2\n") && copied.ends_with("\n4998\n49"));
    assert!(desk.send(Actor::Remote("ana".into()), "one", "os.copy_lines", copy).is_err());
    let put = |version| {
        json!({ "id": "doc", "version": version, "steps": [],
            "put": { "selection": selection, "text": "x" } })
    };
    assert!(desk.send(Actor::Human, "one", "os.edit", put(0)).is_err());
    assert_eq!(desk.seen("one").total, 5000, "somebody has changed it since");
    desk.person("one", "os.edit", put(1));
    assert_eq!(desk.text("one"), "0\nx99");
    desk.undo();
    assert_eq!(desk.seen("one").total, 5000);
}

#[test]
fn an_agent_knows_where_the_person_is() {
    let mut desk = TestDesk::with_document("a.txt", "a\nsome words\nc");
    let selection =
        json!({ "from": { "line": 1, "letter": 5 }, "to": { "line": 1, "letter": 10 } });
    let look = json!({ "id": "doc", "first": 0, "count": 3, "selection": selection });
    desk.person("one", "os.look", look);
    let widgets = desk.os.inspect("one").unwrap()["widgets"].to_string();
    for known in ["\"path\":\"a.txt\"", "\"line_count\":3", "\"caret_line\":2", "\"words\""] {
        assert!(widgets.contains(known), "{known} in {widgets}");
    }
}

#[test]
fn a_file_that_is_gone_says_so() {
    let mut desk = TestDesk::with_document("a.txt", "a");
    fs::remove_file(desk.folder.path().join("home/a.txt")).unwrap();
    desk.person("one", "os.focus", Value::Null);
    desk.os.files_changed();
    desk.passes(100);
    assert!(desk.seen("one").problem.contains("a.txt"));
    let typed = json!({ "id": "doc", "version": 1, "steps": [step(0, &["a"], &["b"])] });
    desk.person("one", "os.edit", typed);
    assert_eq!(desk.read("a.txt"), None);
    desk.write("a.txt", "again");
    desk.os.files_changed();
    desk.passes(100);
    assert_eq!(desk.text("one"), "again");
}

#[test]
fn only_people_type() {
    let mut desk = TestDesk::with_document("a.txt", "a");
    let typed = json!({ "id": "doc", "version": 1, "steps": [step(0, &["a"], &["b"])] });
    assert!(desk.send(Actor::Agent("agent".into()), "one", "os.edit", typed.clone()).is_err());
    let send = Command::Send { window_id: None, msg_type: "os.edit".into(), payload: typed };
    desk.run("one", send);
    assert_eq!(desk.text("one"), "a");
}

#[test]
fn a_comparison_shows_a_file_once_with_its_real_lines() {
    let mut desk = TestDesk::with_document("a.txt", "a\nb\nc");
    let from = desk.labels().len();
    desk.types(step(2, &["c"], &["C"]));
    desk.passes(5000);
    desk.types(step(0, &["a"], &["A"]));
    let to = desk.labels().len();
    desk.run("one", Command::ReadChanges { from, to, run: None });
    let lines = desk.result("one").1["lines"].to_string();
    assert_eq!(lines.matches("a.txt").count(), 1, "{lines}");
    for text in ["\"a\"", "\"A\"", "\"b\"", "\"c\"", "\"C\""] {
        assert_eq!(lines.matches(text).count(), 1, "{text} in {lines}");
    }
}

#[test]
fn capabilities_count_for_documents() {
    let mut desk = TestDesk::new();
    desk.write("a.txt", "a");
    desk.open("weak");
    desk.person("weak", "show", json!({ "path": "a.txt" }));
    assert_eq!(desk.seen("weak").lines.len(), 0);
    assert!(!desk.seen("weak").problem.is_empty());
    assert!(!desk.os.app("weak").unwrap().capabilities().contains(&Capability::FsRead));
}

#[test]
fn words_are_marked_only_where_somebody_looks_for_them() {
    let mut desk = TestDesk::with_document("a.txt", "milk and Milk\nbread");
    assert!(desk.seen("one").colors.is_empty(), "a text has no colors");
    let mut seen = desk.seen("one");
    super::finding::mark_found(&mut seen, "milk");
    let places: Vec<_> = seen.colors.iter().map(Vec::len).collect();
    assert_eq!(places, [2, 0]);
}

#[test]
fn an_app_finds_and_replaces_only_in_what_it_has_open() {
    let mut desk = TestDesk::with_document("a.txt", "a b\na");
    desk.open("two");
    let find = || Command::FindInDocument {
        path: "a.txt".into(),
        words: "a".into(),
        against: String::new(),
        from: Selection::default(),
        back: true,
    };
    let replace = || {
        let replace = Replace { words: "a".into(), with: "c".into(), at: None };
        let path = "a.txt".into();
        Command::EditDocument {
            path,
            steps: Vec::new(),
            replace: Some(replace),
            table: Vec::new(),
            take_back: None,
            style: None,
            comment: None,
            seen: None,
        }
    };
    for command in [find(), replace()] {
        desk.run("two", command);
        assert_eq!(desk.result("two").0, "effect_failed");
    }
    desk.run("one", find());
    let (name, found) = desk.result("one");
    assert_eq!(
        (name.as_str(), &found["total"], &found["index"]),
        ("document_found", &json!(2), &json!(1))
    );
    desk.run("one", replace());
    assert_eq!(desk.read("a.txt").unwrap(), "c b\nc");
    desk.run("one", replace());
    assert_eq!(desk.result("one").0, "effect_failed", "there is nothing left to replace");
}

#[test]
fn a_question_about_replaced_words_shows_the_lines() {
    let mut desk = TestDesk::with_document("a.txt", "a\nb\na");
    let patch = json!({ "type": "text", "content": "patched" }).to_string();
    desk.os.patch_app(Actor::Agent("agent".into()), "one", &patch).unwrap();
    let replace = Replace { words: "a".into(), with: "c".into(), at: None };
    let path = "a.txt".into();
    let steps = Vec::new();
    desk.run(
        "one",
        Command::EditDocument {
            path,
            steps,
            replace: Some(replace),
            table: Vec::new(),
            take_back: None,
            style: None,
            comment: None,
            seen: None,
        },
    );
    let questions = serde_json::to_string(&desk.os.desktop().questions).unwrap();
    assert!(questions.contains("change a.txt"), "{questions}");
    assert_eq!(desk.read("a.txt").unwrap(), "a\nb\na");
    let (id, ..) = desk.question().unwrap();
    desk.person("desktop", "os.permit", json!({ "arg": id }));
    assert_eq!(desk.read("a.txt").unwrap(), "c\nb\nc");
}

#[test]
fn an_app_makes_a_pdf_only_of_what_it_has_open_and_only_among_the_files() {
    let mut desk = TestDesk::with_document("a.md", "a");
    desk.open("two");
    let export =
        |new_path: &str| Command::ExportDocument { path: "a.md".into(), new_path: new_path.into() };
    desk.run("two", export("a.pdf"));
    assert_eq!(desk.result("two").0, "effect_failed");
    // Not as something that could be run, and not outside of the person's files.
    for wrong in ["a.lua", "../a.pdf", "copy-1:/a.pdf"] {
        desk.run("one", export(wrong));
        assert_eq!(desk.result("one").0, "effect_failed", "{wrong}");
    }
}
