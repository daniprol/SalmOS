//! Tier 2, and whole sessions with the demo brain.

use os_core::{Actor, BouncerDecision, Brain, ButtonKind, InMemoryEventStore, UiNode};
use serde_json::{Value, json};

use super::{WORD_COUNT, desk_with, patch, requests};
use crate::harness::{DemoBrain, MockBrain, RecordingBrain, ReplayBrain};
use crate::runtime::test_app::TestDesk;

fn suggest(msg_type: &str, payload: Value) -> BouncerDecision {
    BouncerDecision::ShowGhostHint { label: "Do it".into(), msg_type: msg_type.into(), payload }
}

#[test]
fn a_suggestion_comes_after_a_pause_and_does_what_it_says() {
    let brain = MockBrain::new(vec![]).with_decisions(vec![suggest("clear", Value::Null)]);
    let seen = brain.seen();
    let mut desk = desk_with(brain);
    for text in ["h", "he", "hey"] {
        desk.person("pad", "body", json!({ "value": text }));
        desk.now.set(desk.now.get() + 1000);
        desk.wait();
    }
    assert!(seen.lock().unwrap().events.is_empty(), "the person is still typing");
    desk.now.set(desk.now.get() + 500);
    desk.wait();
    let events = seen.lock().unwrap().events.clone();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].0.message.payload["value"], "hey");
    assert_eq!(events[0].1["model"], json!({ "body": "hey" }));
    assert!(matches!(desk.window("pad").find("os.accept_ghost"),
        Some(UiNode::Button { label, kind: ButtonKind::Ghost, .. }) if label == "Do it"));

    desk.person("pad", "os.accept_ghost", json!({}));
    desk.wait();
    assert_eq!((desk.model("pad")["body"].as_str(), desk.hint("pad")), (Some(""), None));
    assert_eq!(seen.lock().unwrap().events.len(), 1, "what a hint does is not looked at");
}

#[test]
fn suggestions_that_make_no_sense_are_not_shown() {
    let decisions = vec![
        suggest("unknown", json!({})),
        suggest("os.undo", json!({})),
        suggest("os.ask", json!({})),
        BouncerDecision::Ignore,
        suggest("clear", json!({})),
    ];
    let brain = MockBrain::new(vec![]).with_decisions(decisions);
    let seen = brain.seen();
    let mut desk = desk_with(brain);
    for _ in 0..4 {
        desk.person("pad", "clear", json!({}));
        desk.wait();
        assert_eq!(desk.hint("pad"), None);
    }
    desk.person("pad", "clear", json!({}));
    desk.wait();
    assert_eq!(desk.hint("pad").as_deref(), Some("Do it"));
    desk.person("pad", "body", json!({ "value": "x" }));
    assert_eq!(desk.hint("pad"), None, "it was about the text before");

    desk.open("one");
    desk.person("one", "add", json!({}));
    desk.person("pad", "os.focus", json!({}));
    desk.wait();
    assert_eq!(seen.lock().unwrap().events.len(), 5, "windows of the OS are not looked at");
}

#[test]
fn a_small_model_that_fails_says_so_once_and_the_settings_say_why() {
    let brain = MockBrain::new(vec![])
        .with_failure("HTTP 404: no such model")
        .with_failure("HTTP 401: wrong key")
        .with_decisions(vec![BouncerDecision::Ignore, suggest("clear", json!({}))]);
    let mut desk = desk_with(brain);
    let look = |desk: &mut TestDesk| {
        desk.person("pad", "clear", json!({}));
        desk.wait();
        let notes = desk.os.desktop().notices.len();
        (desk.os.system_info().suggestion_problem, notes)
    };
    let (problem, notes) = look(&mut desk);
    assert_eq!((problem.as_deref(), notes), (Some("HTTP 404: no such model"), 1));
    assert_eq!(desk.hint("pad"), None);
    assert!(!format!("{:?}", desk.window("pad")).contains("404"), "it is in nobody's way");

    desk.person("pad", "os.dismiss_notice", json!({}));
    let (problem, notes) = look(&mut desk);
    assert_eq!((problem.as_deref(), notes), (Some("HTTP 401: wrong key"), 0));
    assert_eq!(look(&mut desk), (None, 0));
    look(&mut desk);
    assert_eq!(desk.hint("pad").as_deref(), Some("Do it"));
}

#[test]
fn a_guest_gets_suggestions_and_an_agent_does_not() {
    let brain = MockBrain::new(vec![]).with_decisions(vec![suggest("clear", json!({}))]);
    let seen = brain.seen();
    let mut desk = desk_with(brain);
    for (actor, looks) in [(Actor::Agent("salmos".into()), 0), (Actor::Remote("stdio".into()), 1)] {
        desk.send(actor, "pad", "clear", json!({})).unwrap();
        desk.wait();
        assert_eq!(seen.lock().unwrap().events.len(), looks);
    }
    assert_eq!(desk.hint("pad").as_deref(), Some("Do it"));
}

#[test]
fn suggestions_can_be_switched_off() {
    let brain = MockBrain::new(vec![]).with_decisions(vec![suggest("clear", json!({}))]);
    let seen = brain.seen();
    let mut desk = desk_with(brain);
    desk.os.harness.ambient = false;
    desk.person("pad", "clear", json!({}));
    desk.wait();
    assert!(seen.lock().unwrap().events.is_empty());
}

#[test]
fn the_small_model_cannot_wake_the_large_one_without_the_person() {
    let brain = MockBrain::new(vec![vec![patch("pad", WORD_COUNT)]])
        .with_decisions(vec![BouncerDecision::WakeLlm { prompt: "add a counter".into() }]);
    let seen = brain.seen();
    let mut desk = desk_with(brain);
    desk.person("pad", "clear", json!({}));
    desk.wait();
    assert_eq!(desk.hint("pad").as_deref(), Some("add a counter"));
    assert!(requests(&seen).is_empty());

    desk.person("pad", "os.accept_ghost", json!({}));
    desk.wait();
    assert_eq!(requests(&seen)[0].prompt, "add a counter");
    assert!(desk.window("pad").find("count").is_some());
}

#[test]
fn the_demo_brain_shows_the_whole_experience() {
    let mut desk = desk_with(DemoBrain::default());
    desk.person("pad", "body", json!({ "value": "now I have written enough" }));
    desk.now.set(desk.now.get() + 1500);
    desk.wait();
    assert_eq!(desk.hint("pad").as_deref(), Some("Count the words"));
    desk.person("pad", "os.accept_ghost", json!({}));
    desk.wait();
    assert!(format!("{:?}", desk.window("pad")).contains("Words: 5"));

    desk.ask("desktop", "make a timer");
    desk.ask("desktop", "use the Windows 95 theme");
    desk.wait();
    assert_eq!(desk.os.desktop().theme, "win95");
    desk.person("timer", "start", json!({}));
    for _ in 0..3 {
        desk.now.set(desk.now.get() + 1000);
        desk.wait();
    }
    assert_eq!(desk.model("timer")["seconds"], 3);

    desk.ask("pad", "write a novel");
    desk.wait();
    assert!(desk.failure().unwrap().contains("run date"));
}

#[test]
fn a_recorded_session_can_be_replayed() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("trace.jsonl");
    let play = |brain: Box<dyn Brain>| {
        let store = Box::new(InMemoryEventStore::default());
        let mut desk = TestDesk::with_brain(store, Some(brain));
        desk.open("pad");
        desk.person("pad", "body", json!({ "value": "now I have written enough" }));
        desk.now.set(desk.now.get() + 1500);
        desk.wait();
        desk.person("pad", "os.accept_ghost", json!({}));
        desk.wait();
        desk.ask("pad", "write a novel");
        desk.wait();
        desk.os.desktop()
    };
    let demo = Box::new(DemoBrain::default());
    let recorded = play(Box::new(RecordingBrain::new(demo, &path).unwrap()));
    let replayed = play(Box::new(ReplayBrain::from_file(&path).unwrap()));
    assert!(format!("{recorded:?}").contains("Words: 5"));
    assert_eq!(recorded, replayed);
}
