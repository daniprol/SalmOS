//! Notes saves by itself: when, what undo makes of it, and whom the OS asks first.

use super::*;

fn say(desk: &mut Desk, actor: Actor, msg_type: &str, payload: Value) {
    desk.os.dispatch(Message::new(actor, "notes", msg_type, payload)).unwrap();
}

fn is_asking(desk: &mut Desk) -> bool {
    !desk.os.desktop().questions.is_empty()
}

#[test]
fn a_note_saves_itself_and_that_is_no_step_of_its_own() {
    let mut desk = desk(&[("notes/a.txt", "one")]);
    desk.open("notes");
    desk.act("notes", "pick", Interaction::Pick(0));
    desk.write("notes", "body", "two");
    desk.pause(1000);
    desk.pause(2000);
    assert_eq!(desk.file("notes/a.txt").unwrap(), "two");
    assert_eq!(desk.model("notes")["status"], "");
    desk.open("history");
    assert!(desk.text("history").contains("Notes: typed in body, saved notes/a.txt"));

    desk.os("os.undo", json!({}));
    assert_eq!(desk.file("notes/a.txt").unwrap(), "one");
    assert_eq!(desk.model("notes")["body"], "one");
    desk.pause(5000);
    assert_eq!(desk.file("notes/a.txt").unwrap(), "one", "no old timer saves it again");
    desk.os("os.redo", json!({}));
    assert_eq!(desk.file("notes/a.txt").unwrap(), "two");
    assert_eq!(desk.model("notes")["body"], "two");
}

#[test]
fn a_note_is_saved_a_second_after_the_last_key() {
    let mut desk = desk(&[]);
    desk.open("notes");
    let key = |desk: &mut Desk, text: &str| {
        say(desk, Actor::Human, "body", json!({ "value": text }));
    };
    key(&mut desk, "m");
    desk.pause(600);
    key(&mut desk, "milk");
    desk.pause(600);
    assert_eq!(desk.model("notes")["files"], json!([]), "the person is still writing");
    desk.pause(400);
    assert_eq!(desk.file("notes/milk.txt").unwrap(), "milk");
    assert_eq!(desk.model("notes")["status"], "Saved");
    desk.pause(2000);
    assert_eq!(desk.model("notes")["status"], "");
    assert!(!is_asking(&mut desk));

    desk.os("os.undo", json!({}));
    assert_eq!(desk.file("notes/milk.txt"), None);
    assert_eq!(desk.model("notes")["body"], "");
}

#[test]
fn closing_saves_and_can_be_undone() {
    let mut desk = desk(&[("notes/a.txt", "one")]);
    desk.open("notes");
    desk.act("notes", "pick", Interaction::Pick(0));
    desk.write("notes", "body", "two");
    say(&mut desk, Actor::Human, "os.close", json!({}));
    assert!(desk.os.desktop().windows.is_empty());
    assert_eq!(desk.file("notes/a.txt").unwrap(), "two");
    desk.os("os.undo", json!({}));
    assert_eq!(desk.model("notes")["body"], "two", "the window is back");
    desk.os("os.undo", json!({}));
    assert_eq!(desk.file("notes/a.txt").unwrap(), "one");
}

#[test]
fn another_title_renames_the_file() {
    let mut desk = desk(&[("notes/a.txt", "one")]);
    desk.open("notes");
    desk.act("notes", "pick", Interaction::Pick(0));
    desk.write("notes", "title", "Plans");
    desk.pause(1000);
    assert_eq!(
        (desk.file("notes/a.txt"), desk.file("notes/Plans.txt")),
        (None, Some("one".into()))
    );
    assert_eq!(desk.items("notes", "pick"), ["Plans"]);
    assert_eq!(desk.model("notes")["path"], "notes/Plans.txt");
    desk.os("os.undo", json!({}));
    assert_eq!(
        (desk.file("notes/a.txt"), desk.file("notes/Plans.txt")),
        (Some("one".into()), None)
    );
    assert_eq!(desk.model("notes")["title"], "a");
}

/// What the agent box sends for "Save as note".
fn save_as_note(desk: &mut Desk, title: &str, body: &str) {
    let payload = json!({ "title": title, "body": body });
    let message = json!({ "msg_type": "write", "payload": payload });
    desk.os("os.open", json!({ "app": "notes", "reuse": true, "message": message }));
}

#[test]
fn an_answer_becomes_a_note_in_a_new_window_or_in_the_open_one() {
    let mut desk = desk(&[("notes/Oven.txt", "mine")]);
    save_as_note(&mut desk, "Oven", "Ask Ana.");
    assert_eq!(desk.file("notes/Oven 2.txt").unwrap(), "Ask Ana.");
    assert_eq!(desk.file("notes/Oven.txt").unwrap(), "mine");
    assert_eq!(desk.model("notes")["body"], "Ask Ana.");

    desk.act("notes", "pick", Interaction::Pick(1));
    desk.write("notes", "body", "my words");
    save_as_note(&mut desk, "Fish", "Salmon");
    assert_eq!(desk.file("notes/Oven.txt").unwrap(), "my words", "nothing is lost");
    assert_eq!(desk.file("notes/Fish.txt").unwrap(), "Salmon");
    assert_eq!(desk.items("notes", "pick"), ["Fish", "Oven 2", "Oven"]);
    let model = desk.model("notes");
    assert_eq!((&model["title"], &model["changed"]), (&json!("Fish"), &json!(false)));
    assert_eq!(desk.os.desktop().windows.len(), 1);
    assert!(!is_asking(&mut desk));
}

#[test]
fn an_answer_can_be_the_very_first_note() {
    let mut desk = desk(&[]);
    save_as_note(&mut desk, "", "Salmon swim upstream.\nThen they rest.");
    let saved = desk.file("notes/Salmon swim upstream..txt").unwrap();
    assert_eq!(saved, "Salmon swim upstream.\nThen they rest.");
}

#[test]
fn the_words_of_an_agent_wait_for_the_person() {
    let mut desk = desk(&[("notes/a.txt", "one")]);
    desk.open("notes");
    desk.act("notes", "pick", Interaction::Pick(0));
    let agent = Actor::Agent("claude".into());
    say(&mut desk, agent.clone(), "body", json!({ "value": "better" }));
    desk.pause(5000);
    assert!(!is_asking(&mut desk));
    assert_eq!(desk.file("notes/a.txt").unwrap(), "one");

    say(&mut desk, agent, "save", json!({}));
    desk.answer("os.deny");
    assert_eq!(desk.model("notes")["status"], "Could not save");
    desk.click("notes", "save");
    assert_eq!(desk.file("notes/a.txt").unwrap(), "better");
}

#[test]
fn a_patched_notes_asks_once_when_the_person_says_always() {
    let mut desk = desk(&[("notes/a.txt", "one")]);
    desk.open("notes");
    desk.act("notes", "pick", Interaction::Pick(0));
    desk.os.patch_app(Actor::Agent("claude".into()), "notes", "SAVED = 'Done'").unwrap();
    desk.write("notes", "body", "two");
    desk.pause(1000);
    assert_eq!(desk.file("notes/a.txt").unwrap(), "one");
    let id = match desk.os.desktop().questions.into_iter().next() {
        Some(UiNode::Permission { id, .. }) => id,
        other => panic!("no question: {other:?}"),
    };
    desk.os("os.permit", json!({ "arg": id, "always": true }));
    assert_eq!(desk.file("notes/a.txt").unwrap(), "two");
    assert_eq!(desk.model("notes")["status"], "Done");
    desk.write("notes", "body", "three");
    desk.pause(1000);
    assert!(!is_asking(&mut desk));
    assert_eq!(desk.file("notes/a.txt").unwrap(), "three");
}
