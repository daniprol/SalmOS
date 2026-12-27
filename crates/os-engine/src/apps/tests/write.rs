//! Write, the way a person uses it, with real files.

use std::sync::Arc;
use std::time::Duration;

use os_core::{Actor, Interaction, Message, OsError, Seen, UiNode};
use serde_json::{Value, json};

use super::{Desk, desk_from};

const PLAN: &str = "# Plan\n\nBuy milk and bread.\n\n## Later\n\n- Sleep\n";

/// Two documents in the folder of Write, and one elsewhere.
fn write_app() -> Desk {
    let files = [("documents/Plan.md", PLAN), ("documents/Letter.md", "Hi"), ("todo.md", "- a")];
    let mut desk = desk_from(&files, |config| {
        // Enough of a PDF to see what was in the document.
        config.printer = Some(Arc::new(|seen: &Seen| {
            let texts: Vec<&str> = seen.lines.iter().map(|line| line.text.as_str()).collect();
            match texts.iter().any(|text| text.contains("unprintable")) {
                true => Err(OsError::File("the printer is broken".into())),
                false => Ok(format!("pdf of {}", texts.join("|")).into_bytes()),
            }
        }));
    });
    desk.open("write");
    desk
}

/// Write with the plan on the screen.
fn write_with_plan() -> Desk {
    let mut desk = write_app();
    desk.act("write", "pick", Interaction::Open(1));
    desk.pause(1);
    desk
}

fn say(desk: &mut Desk, msg_type: &str, payload: Value) {
    desk.os.dispatch(Message::new(Actor::Human, "write", msg_type, payload)).unwrap();
}

fn select(desk: &mut Desk, line: usize, from: usize, to: usize) {
    let end = |letter| json!({ "line": line, "letter": letter });
    let selection = json!({ "from": end(from), "to": end(to) });
    let look = json!({ "id": "text", "first": 0, "count": 50, "selection": selection });
    say(desk, "os.look", look);
}

/// The title of the window in front. One that was closed and opened again has another id.
fn title(desk: &mut Desk) -> String {
    let id = desk.os.desktop().focused.unwrap();
    match desk.window(&id) {
        UiNode::Window { title, .. } => title,
        other => panic!("no window: {other:?}"),
    }
}

/// The choice in the toolbar.
fn kind(desk: &mut Desk) -> usize {
    match desk.window("write").find("kind") {
        Some(UiNode::Select { selected_index, .. }) => *selected_index,
        other => panic!("no choice: {other:?}"),
    }
}

fn is_active(desk: &mut Desk, id: &str) -> bool {
    matches!(desk.window("write").find(id), Some(UiNode::Button { active: true, .. }))
}

fn plan(desk: &Desk) -> String {
    desk.file("documents/Plan.md").unwrap()
}

#[test]
fn documents_open_from_the_list_with_their_titles_and_words() {
    let mut desk = write_app();
    assert_eq!(desk.items("write", "pick"), ["Letter", "Plan"]);
    desk.act("write", "pick", Interaction::Open(1));
    desk.pause(1);
    assert_eq!(title(&mut desk), "Plan");
    assert_eq!(desk.items("write", "title"), ["Plan", "Later"]);
    assert!(desk.text("write").contains("7 words"));
    desk.act("write", "title", Interaction::Pick(1));
    assert_eq!(desk.model("write")["show"]["from"], json!({ "line": 5, "letter": 1 }));
    desk.click("write", "all_documents");
    assert_eq!(desk.items("write", "pick"), ["Letter", "Plan"]);
}

#[test]
fn a_new_document_gets_a_free_name() {
    let mut desk = write_app();
    desk.click("write", "new_document");
    desk.click("write", "all_documents");
    desk.click("write", "new_document");
    assert_eq!(title(&mut desk), "Untitled 2");
    assert_eq!(desk.file("documents/Untitled.md").unwrap(), "");
    // An agent can say what is in it, also in a window that it has just opened.
    let payload = json!({ "title": "../Plan", "text": "# New" });
    let message = json!({ "msg_type": "new_document", "payload": payload });
    say(&mut desk, "os.close", json!({}));
    desk.os("os.open", json!({ "app": "write", "message": message }));
    assert_eq!(title(&mut desk), "Plan 2");
    assert_eq!(
        (desk.file("documents/Plan 2.md").unwrap().as_str(), plan(&desk).as_str()),
        ("# New", PLAN)
    );
}

#[test]
fn a_document_from_elsewhere_stays_in_the_list() {
    let mut desk = write_app();
    desk.os("os.open_path", json!({ "path": "todo.md" }));
    assert_eq!(title(&mut desk), "todo");
    desk.click("write", "all_documents");
    assert_eq!(desk.items("write", "pick"), ["Letter", "Plan", "todo"]);
    desk.act("write", "pick", Interaction::Pick(2));
    say(&mut desk, "delete", json!({}));
    assert_eq!((desk.file("todo.md"), desk.items("write", "pick").len()), (None, 2));
}

#[test]
fn the_toolbar_gives_styles_and_takes_them_away() {
    let mut desk = write_with_plan();
    select(&mut desk, 2, 4, 8);
    assert_eq!((kind(&mut desk), is_active(&mut desk, "look:bold")), (0, false));
    desk.click("write", "look:bold");
    assert!(plan(&desk).contains("Buy **milk** and"));
    assert!(is_active(&mut desk, "look:bold"));
    desk.click("write", "look:bold");
    assert_eq!(plan(&desk), PLAN);

    desk.choose("write", "kind", "Heading 2");
    assert!(plan(&desk).contains("\n## Buy milk"));
    assert_eq!(kind(&mut desk), 2);
    desk.click("write", "line:5");
    assert!(plan(&desk).contains("\n- Buy milk"));
    assert!(is_active(&mut desk, "line:5"));
    desk.click("write", "line:5");
    assert_eq!(plan(&desk), PLAN);
    desk.os("os.undo", Value::Null);
    assert!(plan(&desk).contains("\n- Buy milk"), "each style is one step back");
}

#[test]
fn a_pdf_is_made_beside_the_document_and_never_over_another_file() {
    let mut desk = write_with_plan();
    for name in ["Plan.pdf", "Plan (2).pdf"] {
        desk.click("write", "make_pdf");
        assert!(desk.os.run_until_idle(Duration::from_secs(20)));
        let made = desk.file(&format!("documents/{name}"));
        assert!(made.is_some_and(|text| text.starts_with("pdf of # Plan|")), "{name}");
        assert!(desk.text("write").contains(&format!("Saved as documents/{name}")));
    }
    desk.click("write", "open_pdf");
    assert_eq!(desk.os.desktop().focused.as_deref(), Some("viewer"));
    desk.os("os.undo", Value::Null);
    assert_eq!(desk.file("documents/Plan (2).pdf"), None);
    assert!(desk.file("documents/Plan.pdf").is_some());
}

#[test]
fn a_pdf_that_can_not_be_made_says_why() {
    let mut desk = write_with_plan();
    let edit =
        json!({ "step": "lines", "at": 2, "old": ["Buy milk and bread."], "new": ["unprintable"] });
    say(&mut desk, "os.edit", json!({ "id": "text", "version": 1, "steps": [edit] }));
    desk.click("write", "make_pdf");
    assert!(desk.os.run_until_idle(Duration::from_secs(20)));
    assert!(desk.text("write").contains("the printer is broken"));
    assert_eq!(desk.file("documents/Plan.pdf"), None);
}

#[test]
fn a_document_gets_another_name_only_when_it_is_free() {
    let mut desk = write_with_plan();
    say(&mut desk, "rename", json!({}));
    desk.write("write", "value:1", "letter");
    let is_off = |desk: &mut Desk| {
        matches!(desk.window("write").find("done"), Some(UiNode::Button { disabled: true, .. }))
    };
    assert!(is_off(&mut desk));
    desk.write("write", "value:1", "a/b");
    assert!(is_off(&mut desk));
    desk.act("write", "value:1", Interaction::Submit("Big plan".into()));
    assert_eq!((title(&mut desk).as_str(), desk.file("documents/Plan.md")), ("Big plan", None));
    assert_eq!(desk.file("documents/Big plan.md").unwrap(), PLAN);
}

#[test]
fn words_are_found_and_replaced() {
    let mut desk = write_with_plan();
    say(&mut desk, "find", json!({}));
    desk.write("write", "words:1", "l");
    assert!(desk.text("write").contains("1 of 4"));
    desk.click("write", "next");
    assert!(desk.text("write").contains("2 of 4"));
    // The other line of the bar stays at the same place.
    say(&mut desk, "replace", json!({}));
    assert!(desk.text("write").contains("2 of 4"));
    desk.write("write", "words:2", "milk");
    desk.write("write", "with", "tea");
    desk.click("write", "replace_all");
    assert!(plan(&desk).contains("Buy tea and bread."));
    assert!(desk.text("write").contains("Nothing found"));
    desk.click("write", "cancel");
    assert!(desk.window("write").find("words:2").is_none());
}

#[test]
fn a_window_that_comes_back_shows_the_same_document() {
    let mut desk = write_with_plan();
    say(&mut desk, "os.close", json!({}));
    desk.open("write");
    desk.pause(1);
    assert_eq!(title(&mut desk), "Plan");
    let id = desk.os.desktop().focused.unwrap();
    assert_eq!(desk.items(&id, "title"), ["Plan", "Later"]);
}

#[test]
fn a_document_that_is_deleted_elsewhere_says_so() {
    let mut desk = write_with_plan();
    std::fs::remove_file(desk.home.join("documents/Plan.md")).unwrap();
    desk.os.files_changed();
    desk.pause(100);
    assert!(desk.text("write").contains("Plan.md"));
    desk.click("write", "all_documents");
    assert_eq!(desk.items("write", "pick"), ["Letter"]);
}
