//! The mark "Checked by SalmOS" and the review of the person's agent, as the app drawer shows them.

use std::sync::Mutex;

use os_core::ButtonKind;
use os_core::ToolCall;
use os_core::agent::FsOp;

use super::market::{TRIPS, market, market_with, settle, trips};
use super::*;
use crate::harness::{MockBrain, agent};
use crate::wasm::tests::{counter, in_package};

const NOT_CHECKED: &str = "not checked, like most";
const REVIEW: &str =
    "DOES: Shows one town.\nFITS: Yes, it wants nothing.\nODD 3: It only knows Lisbon.";

fn look_at(desk: &mut Desk, address: &str) -> String {
    desk.act("drawer", "find", Interaction::Submit(address.into()));
    settle(desk);
    desk.text("drawer")
}

fn in_agora(desk: &mut Desk) -> String {
    desk.open("drawer");
    desk.choose("drawer", "shelf", "Agora");
    settle(desk);
    desk.text("drawer")
}

fn has_button(desk: &mut Desk, id: &str) -> bool {
    desk.window("drawer").find(id).is_some()
}

fn is_primary(desk: &mut Desk, id: &str) -> bool {
    let button = desk.window("drawer").find(id).cloned();
    matches!(button, Some(UiNode::Button { kind: ButtonKind::Primary, .. }))
}

#[test]
fn the_mark_is_for_exactly_this_code_from_this_place() {
    let repository = Arc::new(Mutex::new(trips(TRIPS)));
    let (mut desk, _) = market(repository.clone());
    // The server says that this account may give marks.
    desk.os("os.github", json!({ "step": "begin" }));
    settle(&mut desk);
    in_agora(&mut desk);
    let page = look_at(&mut desk, "ana/trips");
    assert!(page.contains(NOT_CHECKED), "{page}");
    desk.click("drawer", "check");
    settle(&mut desk);
    let page = desk.text("drawer");
    assert!(page.contains("Who looked at version 1.0") && page.contains("checked 1"), "{page}");

    // The same files somewhere else, and other files at the same place.
    let page = look_at(&mut desk, "eve/trips");
    assert!(page.contains(NOT_CHECKED), "{page}");
    repository.lock().unwrap().version = "1.1".into();
    let page = look_at(&mut desk, "ana/trips");
    assert!(
        page.contains("Who looked at version 1.1") && page.contains("only version 1.0"),
        "{page}"
    );

    repository.lock().unwrap().version = "1.0".into();
    look_at(&mut desk, "ana/trips");
    desk.click("drawer", "get");
    settle(&mut desk);
    assert!(desk.text("drawer").contains("checked 1"));
    let table = format!("{:?}", desk.window("drawer").find("pick").unwrap());
    assert!(table.contains("by SalmOS"), "{table}");

    look_at(&mut desk, "ana/trips");
    desk.click("drawer", "check");
    settle(&mut desk);
    assert!(desk.text("drawer").contains(NOT_CHECKED), "the mark is gone again");
}

#[test]
fn nobody_else_gives_a_mark() {
    let (mut desk, _) = market(Arc::new(Mutex::new(trips(TRIPS))));
    in_agora(&mut desk);
    look_at(&mut desk, "ana/trips");
    assert!(!has_button(&mut desk, "check"), "this person has no such account");
    desk.os("os.github", json!({ "step": "begin" }));
    settle(&mut desk);
    assert!(has_button(&mut desk, "check"));
    for actor in [Actor::Remote("eve".into()), agent()] {
        let _ = desk.os.dispatch(Message::new(actor, "drawer", "check", json!({})));
        settle(&mut desk);
        assert!(desk.text("drawer").contains(NOT_CHECKED));
    }
}

#[test]
fn a_file_has_no_mark_and_an_app_without_a_server_neither() {
    let (mut desk, _) = market(Arc::new(Mutex::new(trips(TRIPS))));
    let nothing = json!({ "key": "online.server", "value": "" });
    desk.os("os.setting", nothing);
    desk.open("drawer");
    let page = look_at(&mut desk, "ana/trips");
    assert!(page.contains("github.com/ana/trips") && !page.contains("hecked"), "{page}");
    assert!(!has_button(&mut desk, "check"));
}

#[test]
fn the_agent_of_the_person_reads_an_app_before_they_get_it() {
    let read = |path: &str| ToolCall::FsOps {
        op: FsOp::Read,
        path: path.into(),
        content: String::new(),
        old: String::new(),
        lines: None,
        to: String::new(),
        words: String::new(),
        page: None,
    };
    let reply = |text: &str| ToolCall::Reply { text: text.into() };
    let brain = MockBrain::new(vec![
        vec![read("app.lua")],
        vec![reply(REVIEW)],
        vec![read("changes.diff")],
        vec![reply("DOES: Shows Porto.\nFITS: Yes.\nODD: nothing")],
    ]);
    let repository = Arc::new(Mutex::new(trips(TRIPS)));
    let (mut desk, _) = market_with(repository.clone(), brain);
    in_agora(&mut desk);
    look_at(&mut desk, "ana/trips");
    let guest = Actor::Remote("eve".into());
    let _ = desk.os.dispatch(Message::new(guest, "drawer", "review", json!({})));
    let _ = desk.os.dispatch(Message::new(agent(), "drawer", "review", json!({})));
    assert_eq!(desk.os.system_info().reviews, [], "it costs the person something");

    desk.click("drawer", "review");
    assert!(desk.text("drawer").contains("reads the code…"));
    settle(&mut desk);
    let page = desk.text("drawer");
    for part in ["Shows one town.", "It only knows Lisbon.", "   3  function view(m)", "no proof"] {
        assert!(page.contains(part), "{part} is missing in {page}");
    }
    assert!(page.contains(NOT_CHECKED), "a review is no mark");
    assert!(page.contains("found 1 thing"), "{page}");
    assert!(!is_primary(&mut desk, "get"), "nobody should get it without reading that");

    // It is about the same code after the person got it, and not about the next version.
    desk.click("drawer", "get");
    settle(&mut desk);
    assert!(desk.text("drawer").contains("It only knows Lisbon."));
    *repository.lock().unwrap() =
        Package { version: "1.1".into(), ..trips(&TRIPS.replace("Lisbon", "Porto")) };
    let page = look_at(&mut desk, "ana/trips");
    assert!(!page.contains("It only knows Lisbon."), "{page}");
    assert!(is_primary(&mut desk, "get"));
    let button = format!("{:?}", desk.window("drawer").find("review").unwrap());
    assert!(button.contains("Review the changes with my agent"), "{button}");
    desk.click("drawer", "review");
    settle(&mut desk);
    let page = desk.text("drawer");
    assert!(page.contains("It went on from its review of version 1.0."), "{page}");
    assert!(page.contains("found nothing odd"), "{page}");
}

#[test]
fn a_compiled_app_says_why_there_is_no_review() {
    let package = in_package(&counter(json!([]), json!([])));
    let package = Package::read(&package).unwrap();
    let (mut desk, _) = market(Arc::new(Mutex::new(package)));
    in_agora(&mut desk);
    let page = look_at(&mut desk, "ana/counter");
    assert!(page.contains("Your agent can't review this app: it is a compiled program"), "{page}");
    assert!(!has_button(&mut desk, "review"));
    desk.click("drawer", "get");
    settle(&mut desk);
    let page = desk.text("drawer");
    assert!(page.contains("Your agent can't review this app"), "{page}");
}
