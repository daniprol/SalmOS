//! What the screens outline after an agent changed an app.

use os_core::{Actor, Outlined, OutlinedPart, Scope};
use serde_json::json;

use crate::harness::agent;
use crate::runtime::test_app::TestDesk;

/// Adds this Lua code to the view of an app, where `window` is what it showed so far.
fn changes(desk: &mut TestDesk, lua: &str) {
    let code = format!(
        "local old = view
function view(m, default)
  local window = old(m, default)
  {lua}
  return window
end"
    );
    desk.os.patch_app(agent(), "pad", &code).unwrap();
}

fn pad() -> TestDesk {
    let mut desk = TestDesk::new();
    desk.open("pad");
    desk
}

fn outlined(desk: &mut TestDesk) -> Option<Outlined> {
    desk.os.desktop().outlined.remove("pad")
}

const COUNT: &str = "table.insert(window.children, Button { id = 'count', label = 'Count' })";

#[test]
fn a_change_is_outlined_and_the_next_one_has_a_higher_turn() {
    let mut desk = pad();
    assert_eq!(outlined(&mut desk), None);
    let old = desk.window("pad").children().len();
    changes(&mut desk, COUNT);
    let first = outlined(&mut desk).unwrap();
    assert_eq!(first.words, ["1 new"]);
    assert_eq!(first.parts, [OutlinedPart { path: vec![old], column: None }]);

    changes(&mut desk, "table.remove(window.children)");
    let second = outlined(&mut desk).unwrap();
    assert!(second.turn > first.turn && second.parts.is_empty());
    assert_eq!(second.words, ["1 removed"]);

    changes(&mut desk, "");
    assert_eq!(outlined(&mut desk).unwrap().words, ["Works differently now"]);
}

#[test]
fn many_changes_are_a_new_look() {
    let mut desk = pad();
    changes(
        &mut desk,
        "for i = 1, 8 do table.insert(window.children, 1, Text(string.rep('x', i))) end",
    );
    let shown = outlined(&mut desk).unwrap();
    assert_eq!(
        (shown.words, shown.parts),
        (vec!["New look".into()], vec![OutlinedPart::default()])
    );
}

#[test]
fn the_star_shows_all_changes_but_not_what_the_person_did() {
    let mut desk = pad();
    changes(&mut desk, COUNT);
    changes(&mut desk, "table.insert(window.children, Text('Hi'))");
    let last = outlined(&mut desk).unwrap();
    assert_eq!(last.words, ["1 new"]);
    desk.person("pad", "body", json!({ "value": "tea" }));
    desk.person("pad", "os.show_changes", json!({}));
    let all = outlined(&mut desk).unwrap();
    assert!(all.turn > last.turn);
    assert_eq!((all.words, all.parts.len()), (vec!["2 new".into()], 2));
}

#[test]
fn without_the_change_there_is_nothing_to_show() {
    let mut desk = pad();
    changes(&mut desk, COUNT);
    desk.person("pad", "os.undo", json!({}));
    assert_eq!(outlined(&mut desk), None);
    desk.person("pad", "os.redo", json!({}));
    desk.person("pad", "os.remove_changes", json!({}));
    assert_eq!(outlined(&mut desk), None);
    assert!(desk.send(Actor::Human, "pad", "os.show_changes", json!({})).is_err());
    assert_eq!(outlined(&mut desk), None);
}

#[test]
fn only_a_person_asks_for_it_and_it_is_no_step_of_the_history() {
    let mut desk = pad();
    changes(&mut desk, COUNT);
    let turn = outlined(&mut desk).unwrap().turn;
    let by = Actor::Agent("agent".into());
    let message = os_core::Message::new(by, "pad", "os.show_changes", json!({}));
    let _ = desk.os.dispatch(message);
    assert_eq!(outlined(&mut desk).unwrap().turn, turn);
    desk.person("pad", "os.show_changes", json!({}));
    desk.person("pad", "os.undo", json!({}));
    assert!(desk.window("pad").find("count").is_none(), "undo is about the change itself");
}

#[test]
fn whoever_shares_the_window_sees_it_and_nobody_else() {
    let mut desk = pad();
    changes(&mut desk, COUNT);
    let mut seen_with = |id: &str| desk.os.desktop_for(&Scope::window(id)).outlined.len();
    assert_eq!((seen_with("pad"), seen_with("other")), (1, 0));
}
