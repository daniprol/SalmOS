//! The search for people, and accounts on GitHub.

use os_core::GitHubSignIn;
use serde_json::json;

use super::hub::{Hub, Someone};
use super::screen::ana_and_ben;

impl Someone {
    fn types(&mut self, words: &str) {
        self.acts("find", json!({ "value": words }));
    }

    fn waits(&mut self, ms: u64) {
        self.desk.now.set(self.desk.now.get() + ms);
        self.rest();
    }
}

#[test]
fn people_appear_while_the_person_types() {
    let (hub, mut ana, mut ben) = ana_and_ben();
    ben.does("os.introduce", json!({ "handle": "ben", "name": "Benita López" }));
    ben.rest();
    hub.typed("ben", "blopez");
    for words in ["b", "bl", "blo", "blop"] {
        ana.types(words);
    }
    assert!(hub.searches().is_empty(), "more letters can come");
    assert!(ana.page().contains("Looking for “blop”"));
    ana.waits(300);
    assert_eq!(hub.searches(), ["blop"]);
    let page = ana.page();
    assert!(page.contains("Benita López") && page.contains("✓ blopez on GitHub"), "{page}");

    // The last ones stay until the new ones are there.
    ana.types("blopx");
    assert!(ana.page().contains("Benita"));
    ana.waits(300);
    assert!(ana.page().contains("Nobody fits “blopx”"));

    ana.acts("find", json!({ "value": "https://github.com/blopez/", "submit": true }));
    assert_eq!(hub.searches().last().unwrap(), "blopez");
    ana.acts("person_add", json!({ "arg": "key-ben" }));
    assert!(ana.page().contains("✓ blopez on GitHub"));
    ana.types("blopez");
    ana.waits(300);
    assert!(ana.page().contains("person_show:key-ben"), "Ana knows Ben already");
    ana.types("ana");
    ana.waits(300);
    assert!(ana.page().contains("Nobody fits"), "nobody looks for themselves");
    ana.types("");
    assert!(ana.page().contains("Your card") || ana.page().contains("@ana"));
}

#[test]
fn a_person_signs_in_with_github() {
    let (hub, mut ana, _ben) = ana_and_ben();
    ana.acts("os.github", json!({ "arg": "begin" }));
    assert!(ana.page().contains("WDJB-MJHT") && ana.page().contains("github.com/login/device"));
    assert_eq!(ana.desk.os.text_to_copy().as_deref(), Some("WDJB-MJHT"));
    ana.waits(5_000);
    assert!(ana.page().contains("WDJB-MJHT"));
    hub.typed("ana", "aruiz");
    ana.waits(5_000);
    assert!(ana.page().contains("You are aruiz on GitHub"));
    ana.acts("os.github", json!({ "arg": "forget" }));
    assert!(ana.page().contains("Sign in with GitHub"));

    ana.acts("os.github", json!({ "arg": "begin" }));
    ana.acts("os.github", json!({ "arg": "cancel" }));
    assert_eq!(ana.desk.os.circle.sign_in, GitHubSignIn::None);
    ana.waits(60_000);
    assert!(ana.page().contains("Sign in with GitHub"), "a late answer changes nothing");
}

#[test]
fn a_stranger_can_not_fake_an_account() {
    let hub = Hub::default();
    let (mut ana, mut ben) = (Someone::new(&hub, "ana", vec![]), Someone::new(&hub, "ben", vec![]));
    ben.desk.open(crate::apps::PEOPLE_ID);
    let about = "✓ torvalds on GitHub";
    ana.does("os.introduce", json!({ "handle": "ana", "about": about }));
    ana.does("os.find_person", json!({ "value": "ben" }));
    ana.rest();
    ana.does("os.add_person", json!({ "person": "key-ben" }));
    ana.rest();
    ben.later();
    ben.acts("who", json!({ "index": 1 }));
    let page = ben.page();
    let (line, fake) = (page.find("No account on GitHub"), page.find(about));
    assert!(line.is_some() && line < fake, "{page}");

    // The server is asked again when the page opens.
    hub.typed("ana", "aruiz");
    ben.acts("person_add", json!({ "arg": "key-ana" }));
    ben.acts("who", json!({ "index": 1 }));
    assert!(ben.page().contains("✓ aruiz on GitHub"));
    ben.does("os.remove_person", json!({ "person": "key-ana" }));
    assert!(ben.desk.os.circle.accounts.is_empty());
}
