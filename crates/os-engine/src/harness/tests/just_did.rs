use os_core::Actor;
use serde_json::json;

use super::*;
use crate::runtime::test_app::TestDesk;

fn desk(path: &str, text: &str) -> TestDesk {
    let mut desk = TestDesk::new();
    desk.write(path, text);
    desk.open("one");
    desk.person("one", "show", json!({ "path": path }));
    desk
}

fn types_as(desk: &mut TestDesk, actor: Actor, at: usize, old: &[&str], new: &[&str]) {
    let lines = |texts: &[&str]| texts.iter().map(|text| Line::from(*text)).collect();
    let step = Step::Lines { at, old: lines(old), new: lines(new) };
    let version = desk.result("one").1["version"].clone();
    let payload = json!({ "id": "doc", "version": version, "steps": [step] });
    desk.send(actor, "one", "os.edit", payload).unwrap();
    // The person is asked about what a guest writes.
    if let Some((id, ..)) = desk.question() {
        desk.person("desktop", "os.permit", json!({ "arg": id }));
    }
    // Longer than a pause of somebody who types, so that it is a change of its own.
    desk.now.set(desk.now.get() + 5000);
    desk.os.tick();
}

fn types(desk: &mut TestDesk, at: usize, old: &[&str], new: &[&str]) {
    types_as(desk, Actor::Human, at, old, new);
}

fn did(desk: &TestDesk) -> Vec<(String, String, String)> {
    let done = desk.os.just_did("one").into_iter();
    done.filter(|it| !it.at.starts_with("shown") && !it.at.starts_with("result"))
        .map(|it| (it.at, it.before, it.after))
        .collect()
}

fn told(at: &str, before: &str, after: &str) -> (String, String, String) {
    (at.into(), before.into(), after.into())
}

#[test]
fn what_was_typed_in_a_file_is_told_as_it_is_in_the_end() {
    let mut desk = desk("a.txt", "title\nmilk\nbread\nsalt\n");
    assert!(did(&desk).is_empty());
    types(&mut desk, 1, &["milk"], &["mi"]);
    types(&mut desk, 1, &["mi"], &["Milk, 2"]);
    types(&mut desk, 3, &["salt"], &["salt", "x"]);
    types(&mut desk, 3, &["salt", "x"], &["Salt, 1", "Oil, 1"]);
    types(&mut desk, 0, &[], &["new"]);
    types(&mut desk, 0, &["new"], &[]);
    let expected = [
        told("a.txt, line 2", "milk", "Milk, 2"),
        told("a.txt, lines 4 to 5", "salt", "Salt, 1\nOil, 1"),
    ];
    assert_eq!(did(&desk), expected);
    assert!(desk.os.can_go_on("one"));
}

#[test]
fn what_others_did_moves_the_lines_and_is_not_told() {
    let mut desk = desk("a.txt", "a\nb\nc\nd\n");
    types(&mut desk, 1, &["b"], &["B"]);
    types_as(&mut desk, Actor::Remote("ana".into()), 0, &["a"], &["1", "2", "a"]);
    assert_eq!(did(&desk), [told("a.txt, line 4", "b", "B")]);
    assert!(!desk.os.can_go_on("one"), "somebody else was last");
    types(&mut desk, 1, &["2"], &[]);
    types_as(&mut desk, Actor::Remote("ana".into()), 2, &["B", "c"], &["x"]);
    types(&mut desk, 3, &["d"], &["D"]);
    let expected = [told("a.txt, line 2", "2", ""), told("a.txt, line 4", "d", "D")];
    let gone = told("a.txt, line 2", "2", "");
    assert_eq!((did(&desk).first(), did(&desk).last()), (Some(&gone), expected.last()));
}

#[test]
fn what_is_taken_back_or_long_ago_is_no_example() {
    let mut desk = desk("a.txt", "a\nb\n");
    types(&mut desk, 0, &["a"], &["A"]);
    types(&mut desk, 1, &["b"], &["B"]);
    desk.person("desktop", "os.undo", json!({}));
    assert_eq!(did(&desk), [told("a.txt, line 1", "a", "A")]);
    desk.now.set(desk.now.get() + RECENT_MS + 10_000);
    assert!(did(&desk).is_empty() && !desk.os.can_go_on("one"));
    types(&mut desk, 1, &["b"], &["B"]);
    assert_eq!(did(&desk), [told("a.txt, line 2", "b", "B")]);
}

#[test]
fn a_model_is_compared_by_its_rows_and_lines() {
    let compare = |before: Value, after: Value| {
        let mut found = Vec::new();
        super::compare("", &before, &after, &mut found);
        found.into_iter().map(|it| (it.at, it.before, it.after)).collect::<Vec<_>>()
    };
    let task = |text: &str, done: bool| json!({ "text": text, "done": done });
    let before = json!({ "tasks": [task("a", false), task("b", false)], "draft": "", "gone": 1 });
    let after = json!({ "tasks": [task("a", false), task("b", true)], "draft": "x" });
    let expected =
        [told("draft", "", "x"), told("tasks[2].done", "false", "true"), told("gone", "1", "")];
    assert_eq!(compare(before, after), expected);
    let rows = compare(json!({ "rows": ["a", "b", "c"] }), json!({ "rows": ["a", "c"] }));
    assert_eq!(rows, [told("rows[2]", "b", "")]);
    let text = compare(json!({ "body": "a\nb\nc" }), json!({ "body": "a\nB\nc" }));
    assert_eq!(text, [told("body, line 2", "b", "B")]);
}

#[test]
fn a_text_that_goes_on_is_one_thing() {
    let mut desk = TestDesk::new();
    desk.open("one");
    for text in ["he", "hello"] {
        desk.person("one", "type", json!({ "value": text }));
        desk.now.set(desk.now.get() + 5000);
    }
    assert_eq!(did(&desk), [told("text", "", "hello")]);
    assert!(!desk.os.can_go_on("one"), "there is nothing like it that could follow");
}
