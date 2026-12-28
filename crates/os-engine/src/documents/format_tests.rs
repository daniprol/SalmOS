//! Files that are no text, with a format made for the tests: each line has a color that the document doesn't show.

use std::fs;
use std::sync::Arc;
use std::time::Duration;

use os_core::document::cells::CELL;
use os_core::document::looks::{CellLook, CellMark};
use os_core::document::objects::Object;
use os_core::{
    Actor, Command, FileFormat, FileLines, Line, LineKind, OsError, Picture, PictureInText, Seen,
};
use serde_json::json;

use super::tests::step;
use crate::runtime::test_app::{SharedStore, TestDesk};

fn row(line: Line) -> Line {
    let text = line.text.replace('/', &CELL.to_string());
    let look = CellLook::Origin(0);
    let cells = vec![CellMark { from: 0, to: line.text.split('/').count(), look }];
    Line { kind: LineKind::Row, text, cells, ..line }
}

/// Lines such as `red|the text`. New lines are `plain`, and nobody can save the word `impossible`. `row|a/b` is a row
/// of a table.
pub fn toy_format() -> FileFormat {
    FileFormat {
        endings: &["toy"],
        read: Arc::new(|bytes| {
            let text = String::from_utf8_lossy(bytes);
            let line = |(at, line): (usize, &str)| {
                let (color, text) = line.split_once('|')?;
                let line = Line { origin: Some(at as u64), ..Line::from(text) };
                Some(if color == "row" { row(line) } else { line })
            };
            let lines: Option<Vec<Line>> = text.lines().enumerate().map(line).collect();
            let read_only = text.starts_with("locked").then(|| "it has a password".into());
            let broken = || OsError::File("this is no toy".into());
            Ok(FileLines { lines: lines.ok_or_else(broken)?, read_only })
        }),
        write: Arc::new(|original, lines| {
            let original = String::from_utf8_lossy(original);
            let colors: Vec<&str> =
                original.lines().map(|it| it.split('|').next().unwrap()).collect();
            if lines.iter().any(|line| line.text.contains("impossible")) {
                return Err(OsError::File("this can't be saved".into()));
            }
            let line = |it: &Line| {
                let color = it.origin.map_or("plain", |at| colors[at as usize]);
                format!("{color}|{}\n", it.text.replace(CELL, "/"))
            };
            Ok(lines.iter().map(line).collect::<String>().into_bytes())
        }),
        // Each one is as wide as the place of its line, and has one pixel.
        pictures: Some(Arc::new(|bytes, _| {
            let text = String::from_utf8_lossy(bytes);
            let pixel = Arc::new(Picture { w: 1, h: 1, pixels: vec![0xff0000] });
            let picture = |(at, line): (usize, &str)| {
                let is_picture = |it: &char| Object::of(*it) == Some(Object::Picture);
                let (letter, w) = (line.chars().find(is_picture)?, at as u32 + 1);
                let (picture, h) = (pixel.clone(), 1);
                Some(PictureInText { letter, w, h, is_alone: false, is_photo: false, picture })
            };
            Ok(text.lines().enumerate().filter_map(picture).collect())
        })),
    }
}

impl TestDesk {
    fn with_toy(text: &str) -> Self {
        let mut desk = TestDesk::with_document("a.toy", text);
        desk.settles();
        desk
    }

    fn settles(&mut self) {
        assert!(self.os.run_until_idle(Duration::from_secs(20)));
    }

    fn edits(&mut self, edit: serde_json::Value) {
        let mut command = json!({ "cmd": "edit_document", "path": "a.toy" });
        command.as_object_mut().unwrap().extend(edit.as_object().unwrap().clone());
        self.run("one", serde_json::from_value(command).unwrap());
    }

    fn refused(&mut self) -> String {
        self.result("one").1["refused"].as_str().unwrap_or_default().into()
    }
}

#[test]
fn it_opens_in_the_background_and_keeps_what_the_document_does_not_show() {
    let mut desk = TestDesk::with_document("a.toy", "red|one\nblue|two\n");
    assert_eq!(desk.seen("one").problem, "Opening…");
    desk.settles();
    assert_eq!((desk.text("one").as_str(), desk.seen("one").problem.as_str()), ("one\ntwo", ""));
    assert_eq!(desk.result("one").1["lines"], 2);

    desk.types(step(1, &["two"], &["new", "two!"]));
    desk.passes(1100);
    assert_eq!(desk.result("one").1["saved"], false);
    desk.settles();
    assert_eq!(desk.result("one").1["saved"], true);
    // A step in plain words changes the first line and adds another one.
    assert_eq!(desk.read("a.toy").unwrap(), "red|one\nblue|new\nplain|two!\n");
}

#[test]
fn it_is_saved_from_the_first_bytes_and_undo_brings_a_line_back_whole() {
    let mut desk = TestDesk::with_toy("red|one\nblue|two\ngreen|three\n");
    desk.types(step(1, &["two"], &[]));
    desk.passes(1100);
    desk.settles();
    assert_eq!(desk.read("a.toy").unwrap(), "red|one\ngreen|three\n");
    desk.undo();
    desk.passes(1100);
    desk.settles();
    assert_eq!(desk.read("a.toy").unwrap(), "red|one\nblue|two\ngreen|three\n");
}

#[test]
fn typing_goes_on_while_it_is_saved() {
    let mut desk = TestDesk::with_toy("red|a\n");
    desk.types(step(0, &["a"], &["ab"]));
    desk.passes(1100);
    desk.types(step(0, &["ab"], &["abc"]));
    desk.settles();
    assert_eq!(
        (desk.text("one").as_str(), desk.read("a.toy").unwrap().as_str()),
        ("abc", "red|ab\n")
    );
    assert_eq!(desk.result("one").1["saved"], false);
    desk.passes(1100);
    desk.settles();
    assert_eq!(desk.read("a.toy").unwrap(), "red|abc\n");
}

#[test]
fn whoever_looks_at_the_file_does_not_have_to_wait() {
    let mut desk = TestDesk::with_toy("red|a\n");
    desk.open("two");
    let read = || Command::ReadFile { path: "a.toy".into(), lines: None };
    desk.types(step(0, &["a"], &["b"]));
    desk.run("two", read());
    assert_eq!(desk.read("a.toy").unwrap(), "red|b\n");
    desk.settles();
    assert_eq!(desk.result("two").1["content"], "b", "as a text, without what no text has");
    // Also when it is being saved just then.
    desk.types(step(0, &["b"], &["c"]));
    desk.passes(1100);
    desk.run("two", read());
    desk.settles();
    assert_eq!(desk.result("two").1["content"], "c");
    assert_eq!((desk.text("one").as_str(), desk.read("a.toy").unwrap().as_str()), ("c", "red|c\n"));
}

#[test]
fn a_save_that_would_lose_something_does_not_happen() {
    let mut desk = TestDesk::with_toy("red|a\n");
    desk.types(step(0, &["a"], &["impossible"]));
    desk.passes(1100);
    desk.settles();
    assert_eq!(desk.refused(), "this can't be saved");
    assert_eq!(desk.read("a.toy").unwrap(), "red|a\n");
    // It is not tried again until something is different.
    desk.passes(5000);
    assert!(desk.os.run_until_idle(Duration::ZERO));
    desk.undo();
    desk.passes(1100);
    desk.settles();
    assert_eq!((desk.refused().as_str(), desk.text("one").as_str()), ("", "a"));
    assert_eq!(desk.result("one").1["saved"], true);
}

#[test]
fn a_window_that_closes_does_not_wait_and_what_can_not_be_saved_is_still_there_later() {
    let mut desk = TestDesk::with_toy("red|a\n");
    let close = || Command::CloseDocument { path: "a.toy".into() };
    desk.types(step(0, &["a"], &["b"]));
    desk.run("one", close());
    desk.passes(1100);
    desk.settles();
    assert_eq!(desk.read("a.toy").unwrap(), "red|b\n");
    assert!(desk.os.documents.loaded.is_empty());

    desk.person("one", "show", json!({ "path": "a.toy" }));
    desk.settles();
    desk.types(step(0, &["b"], &["impossible"]));
    desk.run("one", close());
    desk.passes(1100);
    desk.settles();
    let screen = serde_json::to_string(&desk.os.desktop()).unwrap();
    assert!(screen.contains("a.toy: this can't be saved"), "{screen}");
    desk.person("one", "show", json!({ "path": "a.toy" }));
    assert_eq!(
        (desk.text("one").as_str(), desk.read("a.toy").unwrap().as_str()),
        ("impossible", "red|b\n")
    );
}

#[test]
fn what_another_program_wrote_stays_and_what_was_typed_goes_into_it() {
    let mut desk = TestDesk::with_toy("red|a\nblue|b\n");
    desk.types(step(1, &["b"], &["typed"]));
    desk.write("a.toy", "green|new\nred|a\npink|b\n");
    desk.passes(1100);
    desk.settles();
    assert_eq!(desk.text("one"), "new\na\ntyped");
    desk.passes(1100);
    desk.settles();
    assert_eq!(desk.read("a.toy").unwrap(), "green|new\nred|a\npink|typed\n");
    // Undo finds the line where it is now.
    desk.undo();
    desk.passes(1100);
    desk.settles();
    assert_eq!(desk.read("a.toy").unwrap(), "green|new\nred|a\npink|b\n");
}

#[test]
fn it_is_not_saved_over_a_file_that_changed_in_the_meantime() {
    let mut desk = TestDesk::with_toy("red|a\nblue|b\n");
    desk.types(step(1, &["b"], &["typed"]));
    // The save has begun, and only then the other program writes.
    desk.passes(1100);
    desk.write("a.toy", "green|other\npink|words\n");
    desk.settles();
    assert_eq!(desk.text("one"), "other\nwords");
    assert_eq!(desk.read("a.toy").unwrap(), "green|other\npink|words\n");
    let problems = serde_json::to_string(&desk.window("one")).unwrap();
    assert!(problems.contains("Some of what you typed is not in it"), "{problems}");
}

#[test]
fn a_file_that_can_only_be_read_says_why() {
    let mut desk = TestDesk::with_toy("locked|a\n");
    assert_eq!(desk.result("one").1["read_only"], "it has a password");
    desk.types(step(0, &["a"], &["b"]));
    assert_eq!(desk.text("one"), "a");

    desk.write("a.toy", "no toy");
    desk.os.files_changed();
    desk.passes(100);
    desk.settles();
    assert_eq!(desk.seen("one").problem, "this is no toy");
    desk.write("a.toy", "red|again\n");
    desk.os.files_changed();
    desk.passes(100);
    desk.settles();
    assert_eq!(desk.text("one"), "again");
}

#[test]
fn everything_is_saved_before_the_window_or_the_desktop_closes() {
    let store = SharedStore::default();
    let mut desk = TestDesk::with_store(Box::new(store.clone()));
    desk.write("a.toy", "red|a\n");
    desk.open("one");
    desk.person("one", "show", json!({ "path": "a.toy" }));
    desk.settles();
    desk.types(step(0, &["a"], &["b"]));
    desk.person("one", "os.close", json!(null));
    desk.passes(1100);
    desk.settles();
    assert_eq!(desk.read("a.toy").unwrap(), "red|b\n");
    // The window comes back, and with it the file.
    desk.undo();
    assert_eq!(desk.seen("one").problem, "Opening…");
    desk.settles();
    assert_eq!(desk.text("one"), "b");
    desk.types(step(0, &["b"], &["c"]));
    let path = desk.folder.path().join("home/a.toy");
    let TestDesk { os, folder, .. } = desk;
    drop(os);
    assert_eq!(fs::read_to_string(path).unwrap(), "red|c\n");
    drop(folder);
}

#[test]
fn a_guest_and_a_person_type_in_it_at_once() {
    let mut desk = TestDesk::with_toy("red|milk\n");
    let version = desk.seen("one").version;
    desk.types(step(0, &["milk"], &["oat milk"]));
    let payload =
        json!({ "id": "doc", "version": version, "steps": [step(0, &["milk"], &["milk!"])] });
    desk.send(Actor::Remote("ana".into()), "one", "os.edit", payload).unwrap();
    let (id, ..) = desk.question().unwrap();
    desk.person("desktop", "os.permit", json!({ "arg": id }));
    desk.passes(1100);
    desk.settles();
    assert_eq!(desk.read("a.toy").unwrap(), "red|oat milk!\n");
}

#[test]
fn a_new_file_has_nothing_in_it_and_no_text_becomes_one() {
    let mut desk = TestDesk::with_toy("red|a\n");
    desk.open("two");
    let write = |path: &str, content: &str| Command::WriteFile {
        path: path.into(),
        content: content.into(),
    };
    desk.run("two", write("new.toy", ""));
    assert_eq!(desk.result("two"), ("file_written".into(), json!({ "path": "new.toy" })));
    assert_eq!(desk.read("new.toy").unwrap(), "");
    desk.undo();
    assert_eq!(desk.read("new.toy"), None);
    for (path, content) in [("b.toy", "a text"), ("a.toy", "")] {
        desk.run("two", write(path, content));
    }
    assert_eq!((desk.read("b.toy"), desk.read("a.toy").unwrap()), (None, "red|a\n".into()));
}

#[test]
fn its_lines_say_themselves_what_they_are() {
    let mut desk = TestDesk::with_toy("red|Trip\nblue|# two\n");
    let at = json!({ "from": { "line": 0, "letter": 0 }, "to": { "line": 0, "letter": 4 } });
    let style = |style: serde_json::Value| {
        let mut style = style;
        style["at"] = at.clone();
        json!({ "style": style })
    };
    desk.edits(style(json!({ "kind": { "heading": 1 } })));
    desk.edits(style(json!({ "look": "bold" })));
    desk.edits(style(json!({ "align": "center" })));
    let new = json!([{ "text": "one\ttwo", "kind": "row" }, "plain", { "text": "a", "kind": "numbered" }]);
    desk.edits(json!({ "steps": [{ "step": "lines", "at": 1, "old": [], "new": new }] }));
    let seen = desk.seen("one");
    let title = &seen.lines[0];
    assert_eq!((title.text.as_str(), title.kind), ("Trip", LineKind::Heading(1)), "no signs");
    assert_eq!((title.align, title.marks.len()), (os_core::Align::Center, 1));
    assert_eq!((seen.lines[1].text.as_str(), seen.lines[1].kind), ("one\u{1f}two", LineKind::Row));
    assert_eq!(seen.lines[3].kind, LineKind::Numbered);

    desk.run("one", Command::OutlineDocument { path: "a.toy".into() });
    let outline = desk.result("one").1;
    assert_eq!(outline["titles"], json!([{ "line": 0, "level": 1, "text": "Trip" }]));
}

#[test]
fn its_pictures_come_after_its_lines_and_go_with_them() {
    let [one, two] = [0, 1].map(|number| Object::Picture.letter(number).unwrap());
    let mut desk = TestDesk::with_toy(&format!("red|a\nblue|{one}\ngreen|b{two}\n"));
    let widths = |desk: &mut TestDesk, window: &str| -> Vec<u32> {
        desk.seen(window).pictures.iter().map(|picture| picture.w).collect()
    };
    assert_eq!(widths(&mut desk, "one"), [2, 3]);
    let pixels = Arc::downgrade(&desk.seen("one").pictures[0].picture);
    assert!(pixels.upgrade().is_some(), "it is shared and not copied for each look at it");

    desk.types(step(1, &[&one.to_string()], &[]));
    assert_eq!(widths(&mut desk, "one"), [3]);
    desk.passes(1100);
    desk.settles();
    assert_eq!(widths(&mut desk, "one"), [3], "also after it is saved");
    desk.undo();
    assert_eq!(widths(&mut desk, "one"), [2, 3]);
    desk.open("two");
    desk.person("two", "show", json!({ "path": "a.toy" }));
    assert_eq!(widths(&mut desk, "two"), [2, 3]);

    // Another program puts something else into the file.
    desk.write("a.toy", &format!("red|{two}\n"));
    desk.passes(1100);
    desk.settles();
    assert_eq!(widths(&mut desk, "one"), [1]);
}

#[test]
fn a_printer_gets_the_pictures_also_when_no_window_has_them_yet() {
    let picture = Object::Picture.letter(0).unwrap();
    let mut desk = TestDesk::with_document("a.toy", &format!("red|{picture}\n"));
    desk.os.printer =
        Some(Arc::new(|seen: &Seen| Ok(seen.pictures.len().to_string().into_bytes())));
    desk.settles();
    let (path, new_path) = ("a.toy".into(), "a.pdf".into());
    desk.run("one", Command::ExportDocument { path, new_path });
    desk.settles();
    assert_eq!(desk.read("a.pdf").unwrap(), "1");
}

#[test]
fn rows_and_columns_come_and_go_where_the_person_is() {
    let mut desk = TestDesk::with_toy("red|Prices\nrow|a/b\nrow|c/d\n");
    let look = |desk: &mut TestDesk, line: usize, letter: usize| {
        let at = json!({ "line": line, "letter": letter });
        let selection = json!({ "from": at, "to": at });
        let look = json!({ "id": "doc", "first": 0, "count": 9, "selection": selection });
        desk.person("one", "os.look", look);
    };
    look(&mut desk, 2, 2);
    assert_eq!(desk.result("one").1["cells"], "B2");
    let change = |desk: &mut TestDesk, change: &str, at: &str| {
        desk.edits(json!({ "table": [{ "change": change, "at": at }] }));
        let (kind, payload) = desk.result("one");
        assert_eq!(kind, "document_styled");
        desk.passes(1100);
        desk.settles();
        let to = &payload["selection"]["to"];
        format!(
            "{} {}:{}",
            desk.read("a.toy").unwrap().replace("row|", ""),
            to["line"],
            to["letter"]
        )
    };
    assert_eq!(change(&mut desk, "insert", "B"), "red|Prices\na//b\nc//d\n 2:2");
    look(&mut desk, 2, 2);
    assert_eq!(change(&mut desk, "insert", "3:3"), "red|Prices\na//b\nc//d\nplain|//\n 3:1");
    look(&mut desk, 1, 0);
    assert_eq!(change(&mut desk, "remove", "A:B"), "red|Prices\nb\nd\nplain|\n 1:0");
    // All of it comes back, also after the file was saved and read again.
    desk.undo();
    desk.passes(1100);
    desk.settles();
    assert_eq!(desk.read("a.toy").unwrap(), "red|Prices\nrow|a//b\nrow|c//d\nplain|//\n");
    look(&mut desk, 1, 0);
    assert_eq!(change(&mut desk, "remove", "1:9"), "red|Prices\n 0:0");
    desk.edits(json!({ "table": [{ "change": "insert", "at": "A" }] }));
    let (kind, payload) = desk.result("one");
    assert_eq!(
        (kind.as_str(), payload["error"].as_str()),
        ("effect_failed", Some("invalid data: the caret is in no table"))
    );
}
