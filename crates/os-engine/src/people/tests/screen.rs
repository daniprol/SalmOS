//! The app People, used with its widgets.

use os_core::{Actor, AnswerRule, TalkKind, ToolCall};
use serde_json::json;

use super::hub::{Hub, Someone, befriend};
use crate::apps::{DRAWER_ID, PEOPLE_ID};

impl Someone {
    /// The person sees the page first, and clicks then.
    fn acts(&mut self, msg_type: &str, payload: serde_json::Value) {
        self.page();
        self.desk.person(PEOPLE_ID, msg_type, payload);
        self.rest();
    }

    fn page(&mut self) -> String {
        json!(self.desk.window(PEOPLE_ID)).to_string()
    }
}

fn ana_and_ben() -> (Hub, Someone, Someone) {
    let hub = Hub::default();
    let (mut ana, mut ben) = (Someone::new(&hub, "ana", vec![]), Someone::new(&hub, "ben", vec![]));
    ana.desk.open(PEOPLE_ID);
    ben.desk.open(PEOPLE_ID);
    (hub, ana, ben)
}

#[test]
fn two_people_meet_and_write() {
    let (_hub, mut ana, mut ben) = ana_and_ben();
    ana.acts("find", json!({ "value": "@ben", "submit": true }));
    assert!(ana.page().contains("person_add:key-ben"));
    ana.acts("person_add", json!({ "arg": "key-ben" }));
    assert!(ana.page().contains("Ben has to say yes first"));

    ben.later();
    ben.acts("who", json!({ "index": 1 }));
    assert!(ben.page().contains("Ana wants to write to you"));
    ben.acts("person_add", json!({ "arg": "key-ana" }));
    ana.later();
    ana.acts("person_write", json!({ "value": "Hi Ben", "submit": true }));
    ben.later();
    assert!(ben.page().contains("Hi Ben"));
    assert_eq!(ben.desk.os.circle.news(), 0, "it is on the page in front of Ben");

    ben.acts("who", json!({ "index": 0 }));
    ana.acts("person_write", json!({ "value": "Are you there?" }));
    ana.acts("person_say", json!({}));
    ben.later();
    assert_eq!(ben.desk.os.circle.news(), 1);
    assert!(json!(ben.desk.os.desktop()).to_string().contains("People (1)"));
    // Without an `@`, the same field finds who is known already.
    ben.acts("find", json!({ "value": "an", "submit": true }));
    assert_eq!(ben.desk.os.circle.news(), 0);
    assert!(ben.page().contains("Are you there?"));
}

#[test]
fn the_person_chooses_what_the_agent_may_read_for_somebody() {
    let (_hub, mut ana, mut ben) = ana_and_ben();
    for folder in ["trips", "work/lisbon"] {
        std::fs::create_dir_all(ben.desk.folder.path().join("home").join(folder)).unwrap();
    }
    befriend(&mut ana, &mut ben);
    ben.acts("files_changed", json!({}));
    ben.acts("who", json!({ "index": 1 }));
    ben.acts("person_tab", json!({ "index": 1 }));
    assert!(ben.page().contains("person_folder:work"));
    ben.acts("person_folder", json!({ "arg": "trips", "checked": true }));
    ben.acts("person_path", json!({ "value": "work/lisbon/" , "submit": true }));
    ben.acts("person_rule", json!({ "index": 2 }));
    let contact = ben.desk.os.circle.contacts[0].clone();
    assert_eq!(contact.folders, ["trips", "work/lisbon"]);
    assert_eq!(contact.answers, AnswerRule::ByItself);
    ben.acts("person_folder", json!({ "arg": "trips", "checked": false }));
    assert_eq!(ben.desk.os.circle.contacts[0].folders, ["work/lisbon"]);
}

#[test]
fn the_person_answers_without_an_agent_that_knows_it() {
    let (_hub, mut ana, mut ben) = ana_and_ben();
    befriend(&mut ana, &mut ben);
    ana.acts("who", json!({ "index": 1 }));
    ana.acts("person_ask", json!({ "value": "Which hotel?", "submit": true }));
    ben.later();
    ben.acts("who", json!({ "index": 1 }));
    let talk = ben.desk.os.circle.talks[0].id.clone();
    assert!(ben.page().contains("Ana's agent asks: Which hotel?"));
    let answer = json!({ "arg": talk, "value": "Casa do Rio", "submit": true });
    ben.acts("person_answer", answer);
    assert!(ben.card().is_none(), "the question is answered, so nobody asks again");
    ana.later();
    assert!(ana.page().contains("→ Casa do Rio"));
}

#[test]
fn a_group_is_asked_at_once() {
    let (hub, mut ana, mut ben) = ana_and_ben();
    let mut kim = Someone::new(&hub, "kim", vec![]);
    befriend(&mut ana, &mut ben);
    befriend(&mut ana, &mut kim);
    ana.acts("group_new", json!({}));
    ana.acts("group_name", json!({ "value": "Lisbon trip" }));
    for key in ["key-ben", "key-kim"] {
        ana.acts("group_person", json!({ "arg": key, "checked": true }));
    }
    ana.acts("group_make", json!({}));
    assert!(ana.page().contains("@lisbon-trip"));
    ana.acts("group_ask", json!({ "value": "When do you land?", "submit": true }));
    let asked = ana.desk.os.circle.talks.iter();
    assert_eq!(asked.filter(|it| matches!(it.what, TalkKind::Asked { .. })).count(), 2);
    ana.acts("group_person", json!({ "arg": "key-kim", "checked": false }));
    assert_eq!(ana.desk.os.circle.groups[0].people, ["key-ben"]);
}

#[test]
fn an_agent_sees_who_is_there_and_not_what_they_said() {
    let hub = Hub::default();
    let look = || vec![ToolCall::Reply { text: "ok".into() }];
    let mut ana = Someone::new(&hub, "ana", vec![look()]);
    let mut ben = Someone::new(&hub, "ben", vec![]);
    ana.desk.open(PEOPLE_ID);
    befriend(&mut ana, &mut ben);
    ana.acts("who", json!({ "index": 1 }));
    ana.acts("person_write", json!({ "value": "The code is 4711", "submit": true }));
    assert!(ana.page().contains("4711"));
    ana.desk.send(Actor::Human, PEOPLE_ID, "os.ask", json!({ "prompt": "Who is here?" })).unwrap();
    ana.rest();
    let seen = format!("{:?}", ana.seen.lock().unwrap());
    assert!(seen.contains("Ben") && !seen.contains("4711"), "{seen}");
}

#[test]
fn buttons_work_and_problems_are_on_the_window() {
    let hub = Hub::default();
    let (mut ana, mut ben) = (Someone::new(&hub, "ana", vec![]), Someone::new(&hub, "ben", vec![]));
    for it in [&mut ana, &mut ben] {
        it.desk.open(PEOPLE_ID);
    }
    ana.acts("me_change", json!({}));
    ana.acts("me_handle", json!({ "value": "Ana Maria!" }));
    ana.acts("me_keep", json!({}));
    let shown = json!(ana.desk.os.desktop()).to_string();
    assert!(shown.contains("a @name has 2 to 30"), "{shown}");
    assert!(ana.page().contains("Ana Maria!"), "it stays there to correct it");

    ana.acts("find", json!({ "value": "@ben", "submit": true }));
    ana.acts("person_add", json!({ "arg": "key-ben" }));
    ben.later();
    ben.acts("who", json!({ "index": 1 }));
    ben.acts("os.refuse_person", json!({ "arg": "key-ana" }));
    assert!(ben.desk.os.circle.waiting.is_empty());
    ana.acts("os.remove_person", json!({ "arg": "key-ben" }));
    assert!(ana.desk.os.circle.contacts.is_empty());
}

#[test]
fn an_invitation_opens_with_a_button_and_its_link_is_nowhere() {
    let (hub, mut ana, mut ben) = ana_and_ben();
    befriend(&mut ana, &mut ben);
    let invitation = json!({ "is": "invite", "title": "Trip plan", "link": "quic://secret" });
    hub.put("ana", "ben", invitation);
    ben.later();
    ben.acts("who", json!({ "index": 1 }));
    let talk = ben.desk.os.circle.talks[0].id.clone();
    let shown = json!(ben.desk.os.desktop()).to_string() + &ben.desk.model(PEOPLE_ID).to_string();
    assert!(shown.contains("Ana invited you to") && !shown.contains("quic:"), "{shown}");
    ben.acts("person_join", json!({ "arg": talk }));
    assert!(ben.desk.os.windows.iter().any(|window| window.app.title() == "Trip plan"));
}

const WATER: &str = "app = { title = 'Water', remember = { 'glasses' } }
function init() return { glasses = 0 } end
function update(m, msg) if msg.type == 'drink' then m.glasses = m.glasses + 1 end return m end
function view(m) return Window('Water', { Text('glasses ' .. m.glasses), Button('drink', 'Drink') }) end";

/// Ana has the app Water in her drawer, with two glasses, and its page to share it.
fn with_water(ana: &mut Someone) {
    let window = ana.desk.os.open_app_from_source(crate::harness::agent(), "water", WATER).unwrap();
    ana.desk.person(&window, "os.save_app", json!({}));
    ana.desk.person(&window, "drink", json!({}));
    ana.desk.person(&window, "drink", json!({}));
    ana.desk.open(DRAWER_ID);
    ana.desk.person(DRAWER_ID, "shelf", json!({ "index": 0 }));
    drawer(ana);
    ana.desk.person(DRAWER_ID, "share", json!({}));
}

fn drawer(it: &mut Someone) -> String {
    json!(it.desk.window(DRAWER_ID)).to_string()
}

#[test]
fn an_app_goes_to_a_contact_who_looks_at_it_first() {
    let (_hub, mut ana, mut ben) = ana_and_ben();
    with_water(&mut ana);
    assert!(drawer(&mut ana).contains("os.open:people"), "nobody is there to send it to");
    befriend(&mut ana, &mut ben);
    drawer(&mut ana);
    ana.desk.person(DRAWER_ID, "with_data", json!({ "checked": true }));
    ana.desk.person(DRAWER_ID, "send_app", json!({}));
    ana.rest();
    assert!(drawer(&mut ana).contains("Sent to Ben"));

    ben.later();
    ben.acts("who", json!({ "index": 1 }));
    let talk = ben.desk.os.circle.talks[0].id.clone();
    assert!(ben.page().contains("Ana sent you the app"));
    ben.acts("person_look", json!({ "arg": talk }));
    let page = drawer(&mut ben);
    assert!(page.contains("from @ana") && page.contains("It comes with data"), "{page}");
    assert!(ben.desk.os.saved_apps().is_empty(), "looking keeps nothing");
    ben.desk.person(DRAWER_ID, "get", json!({}));
    let app = ben.desk.os.saved_apps().remove(0);
    assert_eq!((app.info.title.as_str(), app.foreign.len()), ("Water", 1));
    ben.desk.person("desktop", "os.open", json!({ "app": "water" }));
    assert!(json!(ben.desk.window("water")).to_string().contains("glasses 2"));
}

#[test]
fn an_app_that_did_not_get_there_says_so() {
    let (hub, mut ana, mut ben) = ana_and_ben();
    befriend(&mut ana, &mut ben);
    with_water(&mut ana);
    hub.break_down(true);
    ana.desk.person(DRAWER_ID, "send_app", json!({}));
    ana.rest();
    assert!(drawer(&mut ana).contains("It did not get there"));
}

#[test]
fn only_the_person_looks_at_what_somebody_sent_and_a_bad_package_does_nothing() {
    let (hub, mut ana, mut ben) = ana_and_ben();
    befriend(&mut ana, &mut ben);
    let files = json!({ "../app.lua": WATER });
    let package = json!({ "id": "water", "name": "Water", "version": "1", "files": files });
    hub.put("ana", "ben", json!({ "is": "package", "package": package.clone() }));
    ben.later();
    let talk = ben.desk.os.circle.talks[0].id.clone();
    ben.desk.open(DRAWER_ID);
    let look = json!({ "talk": talk });
    let agent = Actor::Agent("agent".into());
    let fake = json!({ "package": package, "source": { "from": "person", "handle": "ana" } });
    ben.desk.send(agent.clone(), DRAWER_ID, "package_given", fake).unwrap();
    assert!(ben.desk.model(DRAWER_ID)["importing"].is_null());
    assert!(ben.desk.send(agent, "desktop", "os.look_at_gift", look.clone()).is_err());
    ben.does("os.look_at_gift", look);
    let page = drawer(&mut ben);
    assert!(page.contains("no path inside of the package") && !page.contains("Get it\""), "{page}");
}
