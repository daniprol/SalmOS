//! What a person copies, and who gets to see it.

use os_core::Actor;

use super::*;

const PRIVATE: &str = "the plan for the surprise party";

/// A desk that allows the clipboard, and what the brain sees.
fn watching_desk(decisions: Vec<BouncerDecision>) -> (TestDesk, Arc<Mutex<Seen>>) {
    let brain = MockBrain::new(vec![]).with_decisions(decisions);
    let seen = brain.seen();
    let mut desk = desk_with(brain);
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
    assert!(seen.lock().unwrap().events.is_empty());
    assert_eq!(requests(&seen)[0].copied, None);
    assert!(!log_of(&desk).contains("os.copied"));
}

#[test]
fn the_agent_offers_to_work_with_a_copied_text() {
    let offer = BouncerDecision::ShowGhostHint {
        label: "Translate it".into(),
        msg_type: "os.ask".into(),
        payload: json!({ "prompt": "Translate the text that I copied" }),
    };
    let (mut desk, seen) = watching_desk(vec![offer]);
    desk.os.copied(PRIVATE).unwrap();
    desk.wait();
    assert_eq!(seen.lock().unwrap().events[0].1["copied"], PRIVATE);
    desk.person("pad", "os.accept_ghost", json!({}));
    desk.wait();
    assert_eq!(requests(&seen)[0].copied.as_deref(), Some(PRIVATE));

    let log = log_of(&desk);
    assert!(log.contains("os.copied") && log.contains(r#"{"characters":31}"#), "{log}");
    assert!(!log.contains(PRIVATE), "{log}");
}

#[test]
fn a_copied_text_is_forgotten() {
    let (mut desk, seen) = watching_desk(vec![]);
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
    let offer = BouncerDecision::WakeLlm { prompt: "Say what I copied".into() };
    let (mut desk, seen) = watching_desk(vec![offer]);
    let guest = || Actor::Remote("ana".into());
    desk.os.copied(PRIVATE).unwrap();
    desk.wait();
    desk.send(guest(), "pad", "os.ask", json!({ "prompt": "what was copied?" })).unwrap();
    desk.wait();
    desk.os.copied(PRIVATE).unwrap();
    desk.wait();
    let _ = desk.send(guest(), "pad", "os.accept_ghost", json!({}));
    desk.wait();
    assert!(!requests(&seen).is_empty());
    assert!(requests(&seen).iter().all(|it| it.copied.is_none()));
}
