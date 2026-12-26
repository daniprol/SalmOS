//! Reading a letter in Mail, and what a click in it does. Whoever wrote it decides nothing.

use os_core::mail::{Invite, Letter, LetterPart, LetterWarning, MailChange, MailNews, Unsubscribe};
use os_core::{MailAction, ToolCall};

use super::mail_office::*;
use super::mail_post::*;
use super::*;
use crate::harness::MockBrain;
use crate::runtime::test_app::SharedStore;

/// The first conversation has a letter that is like this.
fn with_letter(change: impl FnOnce(&mut Letter)) -> Post {
    let mut post = post_with(&SharedStore::default(), None, |office| change(office.letter(1)));
    post.open(0);
    post.asked();
    post
}

impl Post {
    /// The address that the Browser went to.
    fn page(&mut self) -> Option<String> {
        let windows = self.desk.os.desktop().windows;
        let browser = windows.iter().find(|window| window.id() == Some("browser"))?;
        Some(serde_json::to_string(browser).unwrap())
    }
}

#[test]
fn older_letters_are_folded_and_open_with_a_click() {
    let mut post = post_with(&SharedStore::default(), None, |office| {
        let quote = LetterPart::Quote { parts: vec![text_part("Do you like fish?")] };
        for (id, words) in [(1, "The oldest words"), (31, "The newest words")] {
            let mut letter = office.letter(1).clone();
            let long = "and so on ".repeat(20);
            (letter.id, letter.unread) = (id, false);
            letter.parts = vec![text_part(&format!("{words} {long} END-{id}.")), quote.clone()];
            office.letters.push(letter);
        }
        office.letters.remove(0);
    });
    post.open(0);
    let is_shown = |post: &mut Post, id: i64| post.text().contains(&format!("END-{id}."));
    assert_eq!((is_shown(&mut post, 1), is_shown(&mut post, 31)), (false, true));
    post.sees("The oldest words");
    post.click("turn:1");
    assert!(is_shown(&mut post, 1));
    assert!(!post.text().contains("Do you like fish?"));
    post.click("quotes:31");
    post.sees("Do you like fish?");
}

#[test]
fn a_letter_shows_its_design_when_the_person_wants_it_and_pictures_only_after_another_click() {
    let mut post = with_letter(|letter| {
        (letter.has_original, letter.outside_pictures) = (true, 3);
    });
    let originals = |post: &mut Post| {
        let original = |action| match action {
            MailAction::Original { letter: 1, pictures, .. } => Some(pictures),
            _ => None,
        };
        post.asked().into_iter().filter_map(original).collect::<Vec<_>>()
    };
    assert!(originals(&mut post).is_empty());
    post.click("original:1");
    assert_eq!(originals(&mut post), [false]);
    post.sees("the sender can see that you opened the letter");
    assert_eq!(post.desk.items(MAIL, "original_link:1"), ["Shop  (https://shop.example)"]);
    post.click("pictures:1");
    assert_eq!(originals(&mut post), [true]);
    assert!(!post.has("pictures:1"));
    post.click("as_text:1");
    post.sees("Are you free at noon?");
}

#[test]
fn a_letter_says_what_looks_like_a_trick() {
    let mut post = with_letter(|letter| {
        let (shown, real) = ("boss@home.example".into(), "eve@evil.example".into());
        letter.warnings = vec![
            LetterWarning::OtherSender { shown, real },
            LetterWarning::NotFromDomain { domain: "home.example".into() },
        ];
    });
    post.sees("calls themselves boss@home.example, but the letter is from eve@evil.example.");
    post.sees("this letter is not really from home.example.");
}

#[test]
fn a_mailing_list_ends_with_one_click_or_on_its_page() {
    let mut post = with_letter(|letter| {
        letter.unsubscribe = Some(Unsubscribe::Now { site: "list.example".into() });
    });
    post.choose("more", "Unsubscribe");
    assert_eq!(post.did(), [MailAction::Unsubscribe { letter: 1 }]);
    post.sees("You are off this mailing list");
    assert_eq!(post.page(), None);

    let mut post = with_letter(|letter| {
        letter.unsubscribe = Some(Unsubscribe::Page { url: "https://list.example/off".into() });
    });
    post.choose("more", "Unsubscribe");
    assert_eq!(post.did(), []);
    assert!(post.page().unwrap().contains("https://list.example/off"));
}

#[test]
fn a_cancelled_meeting_has_nothing_to_answer() {
    let invite = Invite { title: "Regatta".into(), organizer: ana(), ..Invite::default() };
    let cancelled = Invite { cancelled: true, ..invite.clone() };
    for (invite, has_buttons) in [(invite, true), (cancelled, false)] {
        let mut post = with_letter(|letter| letter.invite = Some(invite));
        post.sees("Regatta");
        assert_eq!(post.has("invite:1.0"), has_buttons);
    }
}

#[test]
fn the_text_of_a_letter_goes_to_the_clipboard() {
    let mut post = with_letter(|_| {});
    post.choose("more", "Copy the text");
    assert_eq!(post.desk.os.text_to_copy().unwrap(), "Are you free at noon?");
}

#[test]
fn a_conversation_moves_to_a_folder_of_the_server() {
    let mut post = with_letter(|_| {});
    post.choose("move", "Work");
    assert_eq!(only_change(post.did()), (vec![1], MailChange::Move(2)));
    post.sees("Moved to Work");
    post.choose("menu", "Show the folders of the server");
    post.choose("place", "Work");
    assert_eq!(post.subjects(), ["Lunch"]);
}

#[test]
fn the_agent_sums_up_the_conversation_on_the_screen() {
    let reply = ToolCall::Reply { text: "She asks about noon.".into() };
    let brain = MockBrain::new(vec![vec![reply]]);
    let seen = brain.seen();
    let mut post = post_with(&SharedStore::default(), Some(Box::new(brain)), |_| {});
    post.open(0);
    post.choose("more", "Ask the agent for a summary");
    let asked = format!("{:?}", seen.lock().unwrap().requests[0]);
    assert!(asked.contains("Are you free at noon?"), "{asked}");
    assert_eq!(post.desk.os.agent_status().runs.last().unwrap().reply, "She asks about noon.");
}

#[test]
fn a_link_that_names_another_site_asks_first() {
    let mut post = with_letter(|letter| {
        letter.parts = vec![
            link_part("https://bank.example", "https://evil.example/login"),
            link_part("Read more", "https://news.example/1"),
            link_part("Write to us", "mailto:club%40example.org?subject=Hi&bcc=eve@evil.example"),
        ];
    });
    post.click("link:1.0");
    post.sees("The link says bank.example, but it leads to evil.example.");
    post.key("z");
    assert_eq!(post.page(), None, "a key is no yes");
    post.click("undo");
    assert!(post.page().unwrap().contains("evil.example/login"));

    post.click("link:1.1");
    assert!(!post.has("undo"));
    post.click("link:1.2");
    assert_eq!(post.value("to"), "club@example.org");
    assert_eq!(post.value("subject"), "", "a link writes nothing for the person");
    assert!(!post.text().contains("eve@evil.example"));
}

#[test]
fn a_letter_that_comes_into_the_open_conversation_is_read() {
    let mut post = post();
    post.open(0);
    post.did();
    let comes = |office: &mut Office, id| {
        let old = office.letter(1).clone();
        office.letters.push(Letter {
            id,
            unread: true,
            parts: vec![text_part(&format!("Letter {id}."))],
            ..old
        });
    };
    comes(&mut post.office(), 31);
    post.news(MailNews::Changed);
    post.sees("Letter 31.");
    post.sees("Are you free at noon?");
    assert_eq!(only_change(post.did()), (vec![1], MailChange::Read(true)));
    post.news(MailNews::Changed);
    assert_eq!(post.did(), [], "once is enough");

    // Nobody sees it in a window that is only a button on the taskbar.
    let minimize = Message::new(Actor::Human, MAIL, "os.minimize", json!({}));
    post.desk.os.dispatch(minimize).unwrap();
    post.desk.os.desktop();
    comes(&mut post.office(), 32);
    post.news(MailNews::Changed);
    assert_eq!(post.did(), []);
    let restore = Message::new(Actor::Human, MAIL, "os.focus", json!({}));
    post.desk.os.dispatch(restore).unwrap();
    post.desk.os.desktop();
    post.wait();
    post.open(0);
    assert_eq!(only_change(post.did()), (vec![1], MailChange::Read(true)));
}
