//! Letters that could not be sent: the list, the letter and the window say so.

use os_core::IconName;
use os_core::mail::{Draft, MailNews};

use super::mail_office::*;
use super::mail_post::*;
use super::*;
use crate::runtime::test_app::SharedStore;

const PROBLEM: &str = "the server knows no such person";

fn letter(id: i64, subject: &str) -> Draft {
    let (to, subject) = ("ana@example.org".into(), subject.into());
    Draft { id, to, subject, body: "Hello".into(), ..Draft::default() }
}

fn with_problem(change: impl FnOnce(&mut Office)) -> Post {
    post_with(&SharedStore::default(), None, |office| {
        office.drafts.extend([letter(7, "Boat"), letter(8, "Half")]);
        office.problems.insert(7, PROBLEM.into());
        change(office);
    })
}

/// The picture and the number of Drafts at the left.
fn place(post: &mut Post) -> (IconName, String) {
    match post.desk.window(MAIL).find("place") {
        Some(UiNode::List { items, notes, icons, .. }) => {
            let at = items.iter().position(|it| it == "Drafts").unwrap();
            (icons[at], notes[at].clone())
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_letter_that_was_not_sent_says_so_wherever_the_person_looks() {
    let mut post = with_problem(|_| {});
    post.sees("A letter was not sent. It is in Drafts");
    assert_eq!(place(&mut post), (IconName::Warning, "1".into()));
    post.click("undo");
    let rows = post.feed().1;
    assert_eq!((&*rows[0].line, &*rows[0].note), ("Boat", "Not sent"));
    assert_eq!(rows[0].icons, [IconName::Warning]);
    assert!(rows[1].icons.is_empty() && rows[1].note != "Not sent");
    post.open(0);
    post.sees("The server knows no such person");
    assert_eq!(post.value("body"), "Hello");

    // It says so only when Mail opens.
    post.news(MailNews::Accounts);
    assert!(!post.text().contains("A letter was not sent"));
}

#[test]
fn several_letters_that_were_not_sent_are_counted() {
    let mut post = with_problem(|office| {
        office.problems.insert(8, PROBLEM.into());
    });
    post.sees("2 letters were not sent. They are in Drafts");
    assert_eq!(place(&mut post), (IconName::Warning, "2".into()));
    post.office().problems.clear();
    post.news(MailNews::Accounts);
    assert_eq!(place(&mut post), (IconName::Pencil, String::new()));
}

#[test]
fn the_outbox_says_why_a_letter_still_waits() {
    let mut post = with_problem(|office| office.outbox.push(office.drafts.remove(0)));
    assert_eq!(place(&mut post), (IconName::Pencil, String::new()), "it still tries");
    post.choose("place", "Outbox");
    assert_eq!(post.feed().1[0].note, "Not sent");
    post.open(0);
    post.sees(&format!("“Boat” was not sent yet, and it tries again: {PROBLEM}"));
    post.click("undo");
    assert_eq!(post.value("body"), "Hello");
}
