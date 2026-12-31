//! What a person copies, and who gets to see it.

use os_core::Actor;

use super::*;

const PRIVATE: &str = "the plan for the surprise party";

/// A desk that allows the clipboard, and what the brain sees.
fn watching_desk() -> (TestDesk, Arc<Mutex<Seen>>) {
    let (mut desk, seen) = desk(vec![]);
    let on = json!({ "key": "clipboard", "value": true });
    desk.person("desktop", "os.setting", on);
    (desk, seen)
}

fn log_of(desk: &TestDesk) -> String {
    desk.os.events().map(|event| json!(event.message).to_string()).collect()
}

#[test]
fn nothing_is_seen_until_the_person_wants_it() {
    let (mut desk, seen) = desk(vec![vec![]]);
    assert!(!desk.os.watches_clipboard());
    desk.os.copied(PRIVATE).unwrap();
    desk.ask("pad", "hello");
    desk.wait();
    assert_eq!(requests(&seen)[0].copied, None);
    assert!(!log_of(&desk).contains("os.copied"));
}

#[test]
fn the_agent_gets_a_copied_text_with_a_request_and_the_log_does_not() {
    let (mut desk, seen) = watching_desk();
    desk.os.copied(PRIVATE).unwrap();
    desk.wait();
    assert!(seen.lock().unwrap().wishes.is_empty(), "copying asks nobody anything");
    desk.os.offer_idea("pad", "os.ask", json!({ "prompt": "Translate what I copied" }));
    desk.person("pad", "os.accept_idea", json!({ "index": 0 }));
    desk.wait();
    assert_eq!(requests(&seen)[0].copied.as_deref(), Some(PRIVATE));

    let log = log_of(&desk);
    assert!(log.contains("os.copied") && log.contains(r#"{"characters":31}"#), "{log}");
    assert!(!log.contains(PRIVATE), "{log}");
}

#[test]
fn a_copied_text_is_forgotten() {
    let (mut desk, seen) = watching_desk();
    desk.os.copied(PRIVATE).unwrap();
    desk.ask("pad", "one");
    desk.wait();
    desk.now.set(desk.now.get() + 10 * 60 * 1000);
    desk.ask("pad", "after ten minutes");
    desk.wait();
    desk.os.copied(PRIVATE).unwrap();
    desk.os.copied("Tr0ub4dor&3").unwrap();
    desk.ask("pad", "after a password");
    desk.wait();
    desk.os.copied(PRIVATE).unwrap();
    for value in [false, true] {
        desk.person("desktop", "os.setting", json!({ "key": "clipboard", "value": value }));
    }
    desk.ask("pad", "after it was off");
    desk.wait();
    let copied: Vec<_> = requests(&seen).iter().map(|it| it.copied.is_some()).collect();
    assert_eq!(copied, [true, false, false, false]);
}

#[test]
fn guests_do_not_get_what_was_copied() {
    let (mut desk, seen) = watching_desk();
    desk.os.copied(PRIVATE).unwrap();
    let guest = Actor::Remote("ana".into());
    desk.send(guest, "pad", "os.ask", json!({ "prompt": "what was copied?" })).unwrap();
    desk.wait();
    assert_eq!(requests(&seen)[0].copied, None);
}

#[test]
fn files_come_with_the_question_of_the_person_and_nobody_else_can_name_one() {
    let (mut desk, seen) = desk(vec![vec![], vec![]]);
    desk.write("a.pdf", "a");
    let ask = json!({ "prompt": "Read it", "files": ["a.pdf", "gone.pdf", "../b.pdf"] });
    desk.person("pad", "os.ask", ask.clone());
    desk.wait();
    assert_eq!(requests(&seen)[0].given, ["a.pdf"]);
    let guest = Actor::Remote("Marta".into());
    let _ = desk.send(guest, "pad", "os.ask", ask);
    desk.wait();
    assert!(requests(&seen).iter().skip(1).all(|request| request.given.is_empty()));
}
