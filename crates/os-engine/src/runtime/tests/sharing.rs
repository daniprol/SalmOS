//! Only the person at this computer invites others, and their other computers have rights of their own.

use std::sync::Arc;

use os_core::{Actor, Command, Message, OsError, Role, Scope, UiNode};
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
fn what_is_refused_is_said_on_the_window() {
    let mut desk = TestDesk::new();
    desk.open("one");
    let send = |desk: &mut TestDesk, msg_type: &str| {
        desk.os.act(Message::new(laptop(), "one", msg_type, json!({ "arg": "editor" })));
        json!(desk.window("one")).to_string()
    };
    assert!(!send(&mut desk, "os.redo").contains("os.dismiss_error"), "there is nothing to redo");
    assert!(send(&mut desk, "os.share").contains("can't send `os.share`"));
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

    let setting = json!({ "key": "clipboard", "value": true });
    assert!(desk.send(laptop(), "desktop", "os.setting", setting).is_err());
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

#[test]
fn a_window_is_shared_from_its_menu() {
    let mut desk = TestDesk::new();
    crate::apps::add_built_in(&mut desk.os.registry);
    desk.open("files");
    desk.open("settings");
    assert_eq!(share_item(&mut desk, "files"), None, "without a network");
    desk.os.join = Some(Arc::new(|_, _, _| Err(OsError::Network("no answer".into()))));
    assert_eq!(share_item(&mut desk, "files"), Some(("Share…".into(), true)));
    assert!(!share_item(&mut desk, "settings").unwrap().1);
    assert!(desk.send(Actor::Human, "settings", "os.share", json!({ "arg": "viewer" })).is_err());

    desk.person("files", "os.offer", json!({}));
    let UiNode::Window { title, .. } = desk.window("share") else { panic!("no window") };
    assert_eq!(title, "Share Files");
    desk.person("share", "may", json!({ "index": 1 }));
    desk.person("share", "send", json!({}));
    let [invite] = desk.os.invites() else { panic!("one invitation") };
    assert_eq!((&invite.scope, invite.role), (&Scope::window("files"), Role::Editor));
    let id = invite.id.clone();
    assert_eq!(desk.os.text_to_copy(), None);
    desk.os.set_link(&id, "quic://here".into());
    assert_eq!(desk.os.text_to_copy().as_deref(), Some("quic://here"));
    assert!(!format!("{:?}", desk.window("share")).contains("quic"), "everybody can see that");

    assert_eq!(sign(&mut desk), "Whoever has the link can use it");
    let looks = |id: &str| Some(id.to_string());
    let guests = [("ana", looks("files")), ("ben", None)];
    desk.os.set_guests(&guests.map(|(name, at)| (name.to_string(), at)).into());
    assert_eq!(sign(&mut desk), "ana can use this window");
    desk.person("files", "os.minimize", json!({}));
    let part = desk.os.desktop_for(&Scope::window("files"));
    assert_eq!(part.windows.len(), 1, "ana still uses it");
    assert!(part.signs.is_empty() && part.windows[0].menu_items().all(|it| it.id != "os.offer"));

    desk.person("files", "os.unshare", json!({}));
    assert!(desk.os.invites().is_empty());
}

/// The label of the item, and whether it can be chosen.
fn share_item(desk: &mut TestDesk, window: &str) -> Option<(String, bool)> {
    let window = desk.window(window);
    let item = window.menu_items().find(|item| item.id == "os.offer")?;
    Some((item.label.clone(), !item.disabled))
}

fn sign(desk: &mut TestDesk) -> String {
    desk.os.desktop().signs["files"].text.clone()
}

#[test]
fn a_guest_who_may_use_a_window_saves_its_files_without_a_question() {
    let mut desk = TestDesk::new();
    desk.open("one");
    for file in ["a.txt", ".env"] {
        desk.write(file, "old");
    }
    let ana = Actor::Remote("ana".into());
    let saves = |desk: &mut TestDesk, file: &str| {
        let commands = json!({ "commands": [write(file, "new")] });
        desk.send(ana.clone(), "one", "run", commands).unwrap();
        desk.question().is_none()
    };
    desk.person("one", "os.share", json!({ "arg": "editor" }));
    assert!(saves(&mut desk, "a.txt"));
    assert_eq!(desk.read("a.txt").as_deref(), Some("new"));
    desk.person("desktop", "os.undo", json!({}));
    assert_eq!(desk.read("a.txt").as_deref(), Some("old"));
    assert!(!saves(&mut desk, ".env"), "a private file");
    let id = desk.question().unwrap().0;
    desk.person("desktop", "os.deny", json!({ "arg": id }));
    desk.person("one", "os.unshare", json!({}));
    desk.person("one", "os.share", json!({ "arg": "viewer" }));
    saves(&mut desk, "a.txt");
    assert_eq!(desk.read("a.txt").as_deref(), Some("old"), "they only watch");
}
