//! What the person puts into a Word file where they are: rows and columns of a table, and pictures.

use os_core::document::objects::Object;
use os_core::{Actor, Command};
use serde_json::json;

use super::tests::step;
use crate::runtime::test_app::TestDesk;

impl TestDesk {
    fn looks_at(&mut self, line: usize, letter: usize) {
        let at = json!({ "line": line, "letter": letter });
        let selection = json!({ "from": at, "to": at });
        let look = json!({ "id": "doc", "first": 0, "count": 9, "selection": selection });
        self.person("one", "os.look", look);
    }

    fn inserts(&mut self, picture: &str) {
        self.inserts_all(picture, &[]);
    }

    fn inserts_all(&mut self, picture: &str, more: &[&str]) {
        let more = more.iter().map(ToString::to_string).collect();
        let (path, picture) = ("a.toy".into(), picture.into());
        self.run("one", Command::InsertPicture { path, picture, more });
        self.settles();
    }

    /// The file as it is a moment later, with `*` for the first picture and `+` for the second.
    fn file(&mut self) -> String {
        self.passes(1100);
        self.settles();
        let [one, two] = [0, 1].map(|number| Object::Picture.letter(number).unwrap());
        self.read("a.toy").unwrap().replace(one, "*").replace(two, "+")
    }
}

#[test]
fn rows_and_columns_come_and_go_where_the_person_is() {
    let mut desk = TestDesk::with_toy("red|Prices\nrow|a/b\nrow|c/d\n");
    desk.looks_at(2, 2);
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
    desk.looks_at(2, 2);
    assert_eq!(change(&mut desk, "insert", "3:3"), "red|Prices\na//b\nc//d\nplain|//\n 3:1");
    desk.looks_at(1, 0);
    assert_eq!(change(&mut desk, "remove", "A:B"), "red|Prices\nb\nd\nplain|\n 1:0");
    // All of it comes back, also after the file was saved and read again.
    desk.undo();
    desk.passes(1100);
    desk.settles();
    assert_eq!(desk.read("a.toy").unwrap(), "red|Prices\nrow|a//b\nrow|c//d\nplain|//\n");
    desk.looks_at(1, 0);
    assert_eq!(change(&mut desk, "remove", "1:9"), "red|Prices\n 0:0");
    desk.edits(json!({ "table": [{ "change": "insert", "at": "A" }] }));
    let (kind, payload) = desk.result("one");
    assert_eq!(
        (kind.as_str(), payload["error"].as_str()),
        ("effect_failed", Some("invalid data: the caret is in no table"))
    );
}

#[test]
fn several_pictures_keep_their_order_and_are_one_step() {
    let mut desk = TestDesk::with_toy("red|one\n");
    desk.write("a.png", "a photo");
    desk.write("b.png", "a photo");
    desk.looks_at(0, 3);
    desk.inserts_all("a.png", &["b.png"]);
    assert!(desk.file().starts_with("red|one*+\n"), "{}", desk.file());
    desk.undo();
    assert!(desk.file().starts_with("red|one\n"), "{}", desk.file());
}

#[test]
fn a_picture_goes_where_the_person_is() {
    let mut desk = TestDesk::with_toy("red|one\nblue|two\n");
    desk.write("beach.png", "a photo");
    desk.write("list.txt", "no photo");
    desk.looks_at(1, 1);
    desk.inserts("beach.png");
    let (kind, payload) = desk.result("one");
    assert_eq!(
        (kind.as_str(), &payload["selection"]["to"]["letter"]),
        ("picture_inserted", &json!(2))
    );
    // Its pixels are there before the file is saved.
    assert_eq!(desk.seen("one").pictures.len(), 1);
    desk.inserts("beach.png");
    assert_eq!(desk.file(), "red|one\nblue|t*+wo\n");
    desk.undo();
    assert_eq!(desk.file(), "red|one\nblue|t*wo\n");

    desk.inserts("list.txt");
    assert_eq!(desk.result("one").1["error"], "file error: this is no picture");
    assert_eq!(desk.file(), "red|one\nblue|t*wo\n");
}

#[test]
fn only_some_files_can_have_pictures() {
    let mut desk = TestDesk::with_document("a.toy", "locked|one\n");
    desk.settles();
    desk.write("beach.png", "a photo");
    desk.inserts("beach.png");
    assert_eq!(desk.result("one").1["error"], "file error: it has a password");
}

#[test]
fn undo_never_brings_the_wrong_picture_back() {
    let [one, two] = [0, 1].map(|number| Object::Picture.letter(number).unwrap());
    let mut desk = TestDesk::with_toy(&format!("red|{one}\nblue|{two}\ngreen|end\n"));
    desk.types(step(0, &[&one.to_string()], &[]));
    // The toy keeps the letters, but a real file counts them again.
    assert_eq!(desk.file(), "blue|+\ngreen|end\n");
    desk.write("a.toy", &format!("blue|{one}!\ngreen|end\n"));
    desk.os.renew_documents();
    desk.settles();
    assert_eq!(desk.text("one"), format!("{one}!\nend"));
    let sent = desk.send(Actor::Human, "desktop", "os.undo", json!(null));
    let refused = sent.err().map(|error| error.to_string());
    desk.settles();
    assert!(refused.unwrap().contains("can't come back"));
    assert_eq!(desk.file(), "blue|*!\ngreen|end\n");
}
