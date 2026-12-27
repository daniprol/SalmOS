//! Only the person at this computer invites others, and their other computers have rights of their own.

use os_core::{Actor, Command, OsError, Role, Scope, UiNode};
use serde_json::json;

use super::{BUTTON, claude, delete, write};
use crate::runtime::test_app::{ALL, TestDesk};

fn laptop() -> Actor {
    Actor::Device("laptop".into())
}

fn others() -> [Actor; 4] {
    [laptop(), Actor::Remote("ana".into()), claude(), Actor::System]
}

#[test]
fn only_the_person_here_invites_and_ends_it() {
    let mut desk = TestDesk::new();
    desk.open("one");
    for actor in others() {
        assert!(desk.send(actor, "one", "os.share", json!({ "arg": "viewer" })).is_err());
    }
    for wrong in [json!({}), json!({ "arg": "owner" }), json!({ "role": "king" })] {
        let result = desk.send(Actor::Human, "one", "os.share", wrong);
        assert!(matches!(result, Err(OsError::Invalid(_))), "{result:?}");
    }
    assert!(desk.send(Actor::Human, "gone", "os.share", json!({ "arg": "viewer" })).is_err());
    assert!(desk.os.invites().is_empty());

    desk.person("one", "os.share", json!({ "arg": "viewer" }));
    desk.person("one", "os.share", json!({ "arg": "viewer" }));
    desk.person("desktop", "os.share", json!({ "role": "editor" }));
    let invites = desk.os.invites().to_vec();
    let shared: Vec<_> = invites.iter().map(|it| (it.scope.clone(), it.role)).collect();
    assert_eq!(shared, [(Scope::window("one"), Role::Viewer), (Scope::Desktop, Role::Editor)]);

    let first = json!({ "arg": invites[0].id });
    for actor in others() {
        assert!(desk.send(actor, "desktop", "os.unshare", first.clone()).is_err());
    }
    desk.person("desktop", "os.unshare", first.clone());
    assert_eq!(desk.os.invites(), &invites[1..]);
    assert!(desk.send(Actor::Human, "desktop", "os.unshare", first).is_err());
}

#[test]
fn code_of_an_agent_cannot_share_when_the_person_clicks() {
    let mut desk = TestDesk::new();
    desk.open("one");
    desk.os.patch_app(claude(), "one", BUTTON).unwrap();
    let share = Command::Send {
        window_id: Some("desktop".into()),
        msg_type: "os.share".into(),
        payload: json!({ "role": "editor" }),
    };
    desk.run("one", share);
    assert!(desk.os.invites().is_empty() && desk.question().is_none());
}

#[test]
fn a_closed_window_is_not_shared_any_more() {
    let mut desk = TestDesk::new();
    desk.open("one");
    desk.open("two");
    desk.person("one", "os.share", json!({ "arg": "editor" }));
    let part = desk.os.desktop_for(&Scope::window("one"));
    assert_eq!(part.windows.iter().filter_map(UiNode::id).collect::<Vec<_>>(), ["one"]);
    desk.person("one", "os.close", json!({}));
    assert!(desk.os.invites().is_empty());
    desk.open("one");
    assert!(desk.os.invites().is_empty(), "nobody was invited to the new one");
}

#[test]
fn a_computer_of_the_person_answers_questions_but_changes_no_settings() {
    let mut desk = TestDesk::new();
    desk.open("one");
    desk.write("a.txt", "x");
    desk.os.request(claude(), "one", delete("a.txt"), &ALL).unwrap();
    let id = desk.question().unwrap().0;
    let ana = Actor::Remote("ana".into());
    assert!(desk.send(ana, "desktop", "os.permit", json!({ "arg": id })).is_err());
    desk.send(laptop(), "desktop", "os.permit", json!({ "arg": id })).unwrap();
    assert_eq!((desk.read("a.txt"), desk.question()), (None, None));

    let dark = json!({ "key": "suggestions", "value": false });
    assert!(desk.send(laptop(), "desktop", "os.setting", dark).is_err());
    assert!(desk.send(laptop(), "desktop", "os.mode", json!({ "mode": "yolo" })).is_err());
    desk.os.request(laptop(), "one", write("b.txt", "new"), &ALL).unwrap();
    desk.send(laptop(), "desktop", "os.undo", json!({})).unwrap();
}

#[test]
fn two_people_who_type_at_once_lose_nothing() {
    let mut desk = TestDesk::new();
    desk.open("pad");
    let ana = Actor::Remote("ana".into());
    let typed = |was: &str, value: &str| json!({ "value": value, "was": was });
    desk.person("pad", "body", typed("", "milk"));
    desk.person("pad", "body", typed("milk", "milk, eggs"));
    // She typed before she saw the eggs.
    desk.send(ana.clone(), "pad", "body", typed("milk", "oat milk")).unwrap();
    assert_eq!(desk.model("pad")["body"], "oat milk, eggs");
    assert!(desk.os.events().all(|event| event.message.payload.get("was").is_none()));
    // Who doesn't say what they saw replaces everything, such as an agent.
    desk.send(ana, "pad", "body", json!({ "value": "tea" })).unwrap();
    assert_eq!(desk.model("pad")["body"], "tea");
}
