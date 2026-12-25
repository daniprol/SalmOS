//! Pausing the agent, and stopping one of its requests.

use os_core::Actor;

use super::*;

#[test]
fn a_paused_agent_keeps_its_requests_and_starts_nothing() {
    let (mut desk, seen) = desk(vec![vec![shell("echo hi"), shell("echo again")], vec![]]);
    desk.ask("pad", "say hi");
    desk.wait();
    desk.person("desktop", "os.pause_agent", json!({}));
    let (id, ..) = desk.question().unwrap();
    desk.person("desktop", "os.permit", json!({ "arg": id }));
    desk.ask("pad", "and then?");
    desk.wait();
    assert_eq!(desk.question(), None, "the second command did not start");
    assert_eq!(requests(&seen).len(), 1);
    let status = desk.os.agent_status();
    assert!(status.paused.is_some() && status.working().is_none());
    assert_eq!(status.exchanges.len(), 2);

    desk.person("desktop", "os.resume_agent", json!({}));
    desk.wait();
    assert!(desk.question().is_some(), "it goes on where it was");
}

#[test]
fn a_restart_does_not_wake_a_paused_agent() {
    let store = SharedStore::default();
    let mut desk = TestDesk::with_store(Box::new(store.clone()));
    desk.person("desktop", "os.pause_agent", json!({}));
    drop(desk);
    let brain = MockBrain::new(vec![vec![]]);
    let seen = brain.seen();
    let mut later = TestDesk::with_brain(Box::new(store), Some(Box::new(brain)));
    later.ask("desktop", "hello");
    later.wait();
    assert!(requests(&seen).is_empty());
}

#[test]
fn only_people_pause_the_agent_or_let_it_go_on() {
    let mut desk = TestDesk::new();
    for actor in [Actor::Agent("salmos".into()), Actor::Agent("hint".into()), Actor::System] {
        for message in ["os.pause_agent", "os.resume_agent"] {
            assert!(desk.send(actor.clone(), "desktop", message, json!({})).is_err());
        }
    }
    desk.send(Actor::Remote("ana".into()), "desktop", "os.pause_agent", json!({})).unwrap();
}

#[test]
fn one_request_is_stopped_and_the_others_stay() {
    let (mut desk, _) = desk(vec![vec![shell("echo hi")], vec![]]);
    desk.ask("pad", "say hi");
    desk.ask("pad", "say more");
    desk.wait();
    let id = desk.os.agent_status().exchanges[1].id.clone();
    desk.person("desktop", "os.cancel", json!({ "id": id }));
    let outcomes: Vec<_> =
        desk.os.agent_status().exchanges.into_iter().map(|it| it.outcome).collect();
    assert_eq!(outcomes, [Outcome::Working, Outcome::Stopped]);
    assert!(desk.question().is_some());
}
