//! People find each other, say yes, and write.

use os_core::{Actor, InMemoryEventStore, TalkKind};
use serde_json::json;

use super::hub::{Hub, Someone, befriend};
use crate::runtime::test_app::SharedStore;

#[test]
fn people_write_only_after_both_said_yes() {
    let hub = Hub::default();
    let (mut ana, mut ben) = (Someone::new(&hub, "ana", vec![]), Someone::new(&hub, "ben", vec![]));
    assert_eq!(ana.desk.os.person_name(), "Ana", "guests see this name");
    ana.does("os.find_person", json!({ "value": "@Nobody" }));
    ana.rest();
    let lookup = &ana.desk.os.circle.lookup;
    assert_eq!((&*lookup.words, lookup.people.len(), lookup.is_done), ("Nobody", 0, true));

    ana.does("os.find_person", json!({ "value": "@Ben" }));
    ana.rest();
    ana.does("os.add_person", json!({ "person": "key-ben" }));
    ana.rest();
    let early = json!({ "person": "key-ben", "value": "Hi" });
    let refused = ana.desk.send(Actor::Human, "desktop", "os.say", early).unwrap_err();
    assert!(refused.to_string().contains("has not said yes yet"), "{refused}");

    // A stranger can only wait.
    hub.put("ana", "ben", json!({ "is": "say", "text": "Buy this" }));
    ben.later();
    assert!(ben.desk.os.circle.talks.is_empty());
    assert_eq!(ben.desk.os.circle.waiting[0].name, "Ana");
    assert_eq!(ben.desk.os.circle.news(), 1);
    ben.does("os.add_person", json!({ "person": "key-ana" }));
    ben.does("os.say", json!({ "person": "@ana", "value": " Hello " }));
    ben.rest();
    ana.later();
    let talk = &ana.desk.os.circle.talks[0];
    assert_eq!(talk.what, TalkKind::Said { text: "Hello".into() });
    assert_eq!((talk.is_new, ana.desk.os.circle.new_from("key-ben")), (true, 1));
    ana.does("os.read_person", json!({ "person": "key-ben" }));
    assert_eq!(ana.desk.os.circle.news(), 0);

    ana.does("os.remove_person", json!({ "person": "key-ben" }));
    ben.does("os.say", json!({ "person": "@ana", "value": "Still there?" }));
    ben.rest();
    ana.later();
    assert!(ana.desk.os.circle.talks.is_empty() && ana.desk.os.circle.contacts.is_empty());
}

#[test]
fn nobody_can_turn_into_somebody_else() {
    let hub = Hub::default();
    let (mut ana, mut ben) = (Someone::new(&hub, "ana", vec![]), Someone::new(&hub, "ben", vec![]));
    befriend(&mut ana, &mut ben);
    let card = |key: &str| json!({ "handle": "mum", "name": "Mum", "about": "new", "key": key, "seal_key": "s", "at_ms": 9 });
    hub.put("ben", "ana", json!({ "is": "hello", "card": card("key-ben") }));
    hub.put("ben", "ana", json!({ "is": "hello", "card": card("key-mum") }));
    ana.later();
    let circle = &ana.desk.os.circle;
    let ben = &circle.contacts[0].card;
    assert_eq!((&*ben.name, &*ben.about, circle.waiting.len()), ("Ben", "new", 0));
}

#[test]
fn only_the_person_decides_about_people() {
    let hub = Hub::default();
    let mut ana = Someone::new(&hub, "ana", vec![]);
    for actor in [Actor::Agent("salmos".into()), Actor::Remote("ben".into()), Actor::System] {
        let payload = json!({ "person": "key-ben", "value": "Hi" });
        for msg_type in
            ["os.say", "os.add_person", "os.change_person", "os.answer_person", "os.github"]
        {
            assert!(ana.desk.send(actor.clone(), "desktop", msg_type, payload.clone()).is_err());
        }
    }
}

#[test]
fn the_circle_is_there_after_a_restart() {
    let hub = Hub::default();
    let store = SharedStore::default();
    let mut ana = Someone::with_store(&hub, "ana", vec![], Box::new(store.clone()));
    let mut ben = Someone::new(&hub, "ben", vec![]);
    befriend(&mut ana, &mut ben);
    ana.does("os.group", json!({ "name": "Lisbon trip", "people": ["key-ben", "key-gone"] }));
    drop(ana);
    let mut ana = Someone::with_store(&hub, "ana", vec![], Box::new(store));
    let circle = ana.desk.os.system_info().circle;
    assert_eq!((circle.contacts.len(), &*circle.groups[0].handle), (1, "lisbon-trip"));
    assert_eq!(circle.groups[0].people, ["key-ben"]);
    ana.does("os.say", json!({ "person": "@ben", "value": "Back" }));
    ana.rest();
    ben.later();
    assert_eq!(ben.desk.os.circle.talks.len(), 1);
}

#[test]
fn without_a_server_nothing_is_lost_and_it_asks_less_often() {
    let hub = Hub::default();
    let (mut ana, mut ben) = (Someone::new(&hub, "ana", vec![]), Someone::new(&hub, "ben", vec![]));
    befriend(&mut ana, &mut ben);
    hub.break_down(true);
    ana.does("os.say", json!({ "person": "@ben", "value": "Hi" }));
    ana.later();
    let circle = &ana.desk.os.circle;
    assert!(circle.talks[0].problem.is_some() && circle.problem.is_some());
    hub.break_down(false);
    ana.later();
    assert_eq!(ana.desk.os.circle.problem, None);

    let mut alone =
        crate::runtime::test_app::TestDesk::with_store(Box::new(InMemoryEventStore::default()));
    let introduce = json!({ "handle": "ana" });
    let error = alone.send(Actor::Human, "desktop", "os.introduce", introduce).unwrap_err();
    assert!(error.to_string().contains("no server is chosen"), "{error}");
}

#[test]
fn a_folder_with_something_private_can_not_be_chosen() {
    let hub = Hub::default();
    let (mut ana, mut ben) = (Someone::new(&hub, "ana", vec![]), Someone::new(&hub, "ben", vec![]));
    befriend(&mut ana, &mut ben);
    for folder in ["trips", ".ssh"] {
        std::fs::create_dir_all(ana.desk.folder.path().join("home").join(folder)).unwrap();
    }
    let mut choose = |folder: &str| {
        let payload = json!({ "person": "key-ben", "folders": [folder] });
        ana.desk.send(Actor::Human, "desktop", "os.change_person", payload)
    };
    for folder in [".", "", ".ssh", "gone", "../home", "/"] {
        assert!(choose(folder).is_err(), "{folder}");
    }
    choose("trips/").unwrap();
    assert_eq!(ana.desk.os.circle.contacts[0].folders, ["trips"]);
}
