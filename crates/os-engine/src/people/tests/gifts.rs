//! An app goes from the drawer of one person to that of another.

use os_core::Actor;
use serde_json::json;

use super::hub::{Someone, befriend};
use super::screen::ana_and_ben;
use crate::apps::DRAWER_ID;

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
