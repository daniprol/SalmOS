//! Putting conversations in order in Mail: archive, trash, stars and sleep, and the way back.

use os_core::mail::{Draft, MailChange, MailPlace};
use os_core::{IconName, MailAction};

use super::mail_post::*;
use super::*;
use crate::runtime::test_app::SharedStore;

fn with_drafts() -> Post {
    post_with(&SharedStore::default(), None, |office| {
        for (id, subject) in [(71, "Half"), (72, "Done")] {
            let subject = subject.into();
            office.drafts.push(Draft { id, subject, body: "words".into(), ..Draft::default() });
        }
    })
}

#[test]
fn keys_put_conversations_in_order_and_z_takes_it_back() {
    let expected = [
        ("e", MailChange::Archive, "Archived"),
        ("#", MailChange::Trash, "Moved to the trash"),
        ("delete", MailChange::Trash, "Moved to the trash"),
        ("!", MailChange::Spam, "Marked as spam"),
    ];
    let mut post = post();
    post.key("j");
    for (key, change, said) in expected {
        post.key("k");
        post.asked();
        post.key(key);
        assert_eq!(only_change(post.did()), (vec![1], change));
        post.sees(said);
        assert_eq!(post.subjects(), ["Boat"], "{key}");
        post.key("z");
        assert!(matches!(post.did().as_slice(), [MailAction::Undo { .. }]));
        post.sees("Undone");
        assert_eq!(post.subjects(), ["Lunch", "Boat"]);
    }
    post.key("e");
    post.click("undo");
    assert_eq!(post.subjects().len(), 2, "the button does the same");
    post.key("z");
    assert_eq!(post.subjects().len(), 2, "there is nothing left to take back");
}

#[test]
fn a_star_comes_and_goes() {
    let mut post = post();
    post.key("j");
    for is_starred in [true, false] {
        post.key("s");
        assert_eq!(only_change(post.did()), (vec![1], MailChange::Star(is_starred)));
        assert_eq!(post.feed().1[0].icons.contains(&IconName::Star), is_starred);
    }
}

#[test]
fn a_conversation_sleeps_until_the_morning_or_a_typed_time() {
    let mut post = post();
    post.key("j");
    let now = post.desk.now.get();
    post.key("h");
    let (threads, MailChange::Snooze(until)) = only_change(post.did()) else { panic!() };
    assert_eq!(threads, [1]);
    assert!(until > now && until < now + 48 * 3_600_000, "{until}");
    post.sees("Comes back: Tomorrow, 08:00");
    assert_eq!(post.subjects(), ["Boat"]);
    post.key("z");

    post.key("k");
    post.asked();
    post.choose("snooze", "Another time…");
    post.write("typed_time", "2020-01-01 09:00");
    post.act("typed_time", Interaction::Submit("2020-01-01 09:00".into()));
    assert_eq!(post.did(), [], "that is over");
    post.act("typed_time", Interaction::Submit("2030-05-17 09:30".into()));
    assert!(matches!(only_change(post.did()).1, MailChange::Snooze(_)));
    post.sees("Friday, 17 May 2030, 09:30");
}

#[test]
fn several_conversations_change_together() {
    let mut post = post();
    post.in_list(Interaction::Mark(0));
    post.in_list(Interaction::Mark(1));
    post.sees("2 chosen");
    post.click("archive");
    assert_eq!(only_change(post.did()), (vec![1, 2], MailChange::Archive));
    post.sees("2 archived");
    post.sees("Nothing is waiting for you");
}

/// The row menu: the labels of what can be chosen.
fn row_menu(post: &mut Post) -> Vec<String> {
    let window = post.desk.window(MAIL);
    window
        .menu_items()
        .filter(|item| !item.is_line() && !item.disabled)
        .map(|item| item.label.clone())
        .collect()
}

fn choose_in_menu(post: &mut Post, id: &str) {
    post.desk.menu(MAIL, id);
    post.wait();
}

fn right_click(post: &mut Post, row: usize) {
    post.in_list(Interaction::Choose { index: Some(row), selected: vec![row] });
}

#[test]
fn a_right_click_chooses_a_row_without_opening_it() {
    let mut post = post();
    assert_eq!(row_menu(&mut post), [""; 0], "nothing is chosen");
    right_click(&mut post, 1);
    assert!(!post.has("close"), "it stays unread");
    assert_eq!(row_menu(&mut post)[..2], ["Reply", "Reply to all"]);
    choose_in_menu(&mut post, "row:spam");
    assert_eq!(only_change(post.did()), (vec![2], MailChange::Spam));

    post.key("z");
    post.did();
    post.in_list(Interaction::Mark(0));
    post.in_list(Interaction::Mark(1));
    assert!(!row_menu(&mut post).contains(&"Reply".into()), "there are two");
    right_click(&mut post, 0);
    choose_in_menu(&mut post, "archive");
    assert_eq!(only_change(post.did()), (vec![1], MailChange::Archive));
}

#[test]
fn beside_an_open_letter_a_right_click_opens_the_other_one() {
    let mut post = post();
    post.open(0);
    right_click(&mut post, 1);
    post.sees("The boat is ready.");
    choose_in_menu(&mut post, "row:reply");
    assert!(post.has("send"));
}

#[test]
fn the_next_conversation_opens_when_one_leaves() {
    let mut post = post();
    post.open(0);
    post.click("trash");
    post.sees("The boat is ready.");
    post.key("e");
    post.sees("Nothing is waiting for you");
    assert!(!post.has("close"), "nothing is open anymore");
}

#[test]
fn deleting_for_ever_asks_first() {
    let mut post = post_with(&SharedStore::default(), None, |office| {
        office.rows[0].0 = MailPlace::Trash;
    });
    post.open(0);
    assert!(!post.desk.items(MAIL, "more").contains(&"Delete for ever".into()));
    post.choose("place", "Trash");
    post.open(0);
    post.did();
    post.choose("more", "Delete for ever");
    post.sees("Nobody can bring it back");
    post.key("z");
    assert_eq!(post.did(), [], "a key is no yes");
    post.click("undo");
    assert_eq!(only_change(post.did()), (vec![1], MailChange::Delete));
    post.sees("Deleted for ever");
}

#[test]
fn throwing_drafts_away_asks_first() {
    let mut post = with_drafts();
    post.choose("place", "Drafts");
    post.key("j");
    post.key("#");
    post.sees("Throw away what you wrote?");
    post.key("z");
    post.click("dismiss");
    assert_eq!(post.did(), []);
    post.key("#");
    post.click("undo");
    assert_eq!(post.did(), [MailAction::DropDraft { draft: 71 }]);
    assert_eq!(post.subjects(), ["Done"]);
}

#[test]
fn a_question_goes_away_with_the_place_that_it_is_about() {
    let mut post = post_with(&SharedStore::default(), None, |office| {
        office.rows[0].0 = MailPlace::Trash;
        office.drafts.push(Draft { id: 1, subject: "Half".into(), ..Draft::default() });
    });
    post.choose("place", "Trash");
    post.open(0);
    post.choose("more", "Delete for ever");
    post.sees("Nobody can bring it back");
    post.choose("place", "Drafts");
    assert!(!post.has("undo"));
    post.sees("Half");
    assert!(!post.text().contains("1 chosen"));
}

#[test]
fn keys_wait_for_the_rows_of_the_new_place() {
    // The draft and the conversation have the same number.
    let mut post = post_with(&SharedStore::default(), None, |office| {
        office.drafts.push(Draft { id: 2, subject: "Half".into(), ..Draft::default() });
    });
    post.choose("place", "Drafts");
    post.hold("list");
    post.choose("place", "Inbox");
    for key in ["j", "e", "x", "#", "s", "o", "r"] {
        post.key(key);
    }
    assert_eq!(post.did(), []);
    post.let_all_go();
    post.key("j");
    post.key("e");
    assert_eq!(only_change(post.did()), (vec![1], MailChange::Archive));
}

#[test]
fn keys_begin_an_answer_to_the_chosen_conversation() {
    for (key, subject, cc) in
        [("r", "Re: Boat", ""), ("a", "Re: Boat", "bea@example.org"), ("f", "Fwd: Boat", "")]
    {
        let mut post = post();
        post.key("j");
        post.key("j");
        post.key(key);
        post.sees("The boat is ready.");
        assert_eq!(post.value("subject"), subject, "{key}");
        assert_eq!(post.office().drafts[0].cc, cc, "{key}");
    }
}

#[test]
fn a_change_says_which_letters_are_meant() {
    let mut post = post_with(&SharedStore::default(), None, |office| {
        office.add(3, "Gone", Vec::new());
        office.rows[2].0 = MailPlace::Trash;
    });
    let place = |post: &mut Post| {
        post.key("j");
        post.key("s");
        match post.did().as_slice() {
            [MailAction::Change { place, .. }] => *place,
            other => panic!("{other:?}"),
        }
    };
    assert_eq!(place(&mut post), Some(MailPlace::Inbox));
    // A search looks everywhere, but not in the trash.
    post.write("search:0", "boat");
    assert_eq!(place(&mut post), None);
    post.click("search_end");
    post.choose("place", "Trash");
    assert_eq!(place(&mut post), Some(MailPlace::Trash));
    post.write("search:0", "gone");
    assert_eq!(place(&mut post), Some(MailPlace::Trash));
}
