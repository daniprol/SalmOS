//! A guest who looks at Mail from another computer: nothing happens in the name of the person, and nothing
//! looks as if it had happened.

use os_core::mail::{Draft, MailChange, MailHint, MailNews};

use super::mail_post::*;
use super::*;
use crate::runtime::test_app::SharedStore;

#[test]
fn a_guest_sends_nothing_from_the_persons_account() {
    let mut post = post_with(&SharedStore::default(), None, |office| {
        let (id, to) = (7, "ana@example.org".into());
        let (subject, body) = ("Boat".into(), "Hello".into());
        office.drafts.push(Draft { id, to, subject, body, ..Draft::default() });
    });
    post.choose("place", "Drafts");
    post.open(0);
    post.asked();
    post.guest("send", json!({}));
    assert!(post.error().contains("only the person can send a letter"));
    assert_eq!((post.did(), post.question()), (vec![], None));
    assert_eq!(post.office().drafts.len(), 1);
}

#[test]
fn the_letter_stays_on_the_screen_when_a_guest_presses_send() {
    let mut post = post();
    post.hold("keep_draft");
    post.click("write");
    post.write("to", "ana@example.org");
    post.write("subject", "Boat");
    post.write("body", "Precious words");
    post.guest("send", json!({}));
    assert_eq!(post.value("body"), "Precious words");
    post.let_all_go();
    assert_eq!(post.value("body"), "Precious words");
    assert_eq!(post.drafts(), ["Precious words"]);
}

#[test]
fn what_a_guest_opens_stays_new_and_nobody_is_asked() {
    let mut post = post();
    post.guest("letters", json!({ "index": 0 }));
    post.sees("Are you free at noon?");
    assert_eq!((post.question(), post.did()), (None, vec![]));
    post.open(0);
    assert_eq!(only_change(post.did()), (vec![1], MailChange::Read(true)));
    post.guest("letters", json!({ "index": 0 }));
    post.news(MailNews::Changed);
    assert_eq!((post.question(), post.did()), (None, vec![]));
}

#[test]
fn a_code_that_a_guest_does_not_get_is_not_said_to_be_there() {
    let mut post = post_with(&SharedStore::default(), None, |office| {
        office.row(1).hint = Some(MailHint::Code { code: "123".into() });
    });
    post.guest("letters", json!({ "index": 0, "accept": true }));
    post.error();
    assert!(!post.text().contains("is on the clipboard"));
}
