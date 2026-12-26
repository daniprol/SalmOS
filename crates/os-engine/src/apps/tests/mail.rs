//! Mail as the person uses it: the list, reading, and putting conversations in order.

use os_core::mail::{MailChange, MailNews, MailPlace, MailQuery};
use os_core::{IconName, MailAction};

use super::mail_office::*;
use super::mail_post::*;
use super::*;
use crate::runtime::test_app::SharedStore;

const READ: MailChange = MailChange::Read(true);

/// The places and how many rows that the engine was asked for.
fn lists(asked: Vec<MailAction>) -> Vec<(MailQuery, usize, usize)> {
    let list = |action| match action {
        MailAction::List { query, first, count } => Some((query, first, count)),
        _ => None,
    };
    asked.into_iter().filter_map(list).collect()
}

#[test]
fn the_inbox_has_a_row_for_each_conversation() {
    let mut post = post_with(&SharedStore::default(), None, |office| {
        let row = office.row(2);
        (row.letters, row.starred, row.has_files) = (3, true, true);
        row.people = vec![ana(), person("", "me@home.example")];
        office.row(1).subject = " ".into();
    });
    let (_, rows, total) = post.feed();
    assert_eq!((rows.len(), total), (2, 2));
    assert_eq!((rows[0].title.as_str(), rows[0].line.as_str()), ("Ana Lopez", "(no subject)"));
    assert_eq!((rows[0].start.as_str(), rows[0].strong), ("Are you free at noon?", true));
    assert_eq!((rows[1].title.as_str(), rows[1].strong), ("Ana, me (3)", false));
    assert_eq!(rows[1].icons, [IconName::Star, IconName::Attach]);
    post.sees("2 conversations");
    assert_eq!(post.desk.window("mail").find("setup"), None);
}

#[test]
fn a_conversation_that_the_person_opens_is_read_then() {
    let mut post = post();
    post.open(0);
    post.sees("Are you free at noon?");
    assert_eq!(only_change(post.did()), (vec![1], READ));
    assert!(!post.feed().1[0].strong);
    post.open(1);
    post.sees("The boat is ready.");
    assert_eq!(post.did(), [], "this one was read before");

    // Whoever marks it as new wants it to stay like that.
    post.open(0);
    post.key("u");
    assert_eq!(only_change(post.did()), (vec![1], MailChange::Read(false)));
    post.news(MailNews::Changed);
    assert_eq!(post.did(), []);
    assert!(post.feed().1[0].strong);
}

#[test]
fn what_an_agent_opens_stays_new_until_the_person_reads_it() {
    let mut post = post();
    post.agent("read", json!({ "thread": 1 }));
    post.news(MailNews::Changed);
    post.sees("Are you free at noon?");
    assert_eq!((post.did(), post.question()), (vec![], None));
    post.open(0);
    assert_eq!(only_change(post.did()), (vec![1], READ));
}

#[test]
fn a_long_list_comes_in_parts() {
    let mut post = post_with(&SharedStore::default(), None, |office| {
        (3..=250).for_each(|id| office.add(id, &format!("Letter {id}"), Vec::new()));
    });
    let (_, rows, total) = post.feed();
    assert_eq!((rows.len(), total), (100, 250));
    post.in_list(Interaction::Need(150, 90));
    assert_eq!(lists(post.asked()), [(MailQuery::default(), 150, 90)]);
    assert_eq!(post.subjects()[0], "Letter 151");
    // The rows count from the start of the whole list.
    post.open(151);
    assert!(post.asked().contains(&MailAction::Open { thread: 152 }));
    post.in_list(Interaction::Need(0, 9_999));
    assert_eq!(lists(post.asked())[0].2, 500, "never more than this at once");
}

#[test]
fn the_search_finds_with_every_letter_and_ends_where_it_began() {
    let mut post = post_with(&SharedStore::default(), None, |office| {
        office.rows[1].0 = MailPlace::Archive;
    });
    post.choose("place", "Archive");
    assert_eq!(post.subjects(), ["Boat"]);
    post.asked();
    for words in ["n", "noon"] {
        post.write("search:0", words);
        let wanted = MailQuery { place: MailPlace::Archive, words: words.into(), account: None };
        assert_eq!(lists(post.asked()), [(wanted, 0, 100)]);
    }
    assert_eq!(post.subjects(), ["Lunch"]);
    post.write("search:0", "nothing like this");
    post.sees("Nothing found");
    post.click("search_end");
    assert_eq!(post.subjects(), ["Boat"]);
}

#[test]
fn a_search_that_the_person_keeps_is_there_after_the_next_start() {
    let store = SharedStore::default();
    let mut post = post_with(&store, None, |_| {});
    post.write("search:0", "noon");
    post.click("keep_search");
    post.choose("place", "Inbox");
    assert_eq!(post.subjects(), ["Lunch", "Boat"]);
    drop(post);

    let mut post = post_with(&store, None, |_| {});
    assert_eq!(post.value("search:0"), "", "it begins in the inbox");
    post.choose("place", "noon");
    assert_eq!(post.subjects(), ["Lunch"]);
    post.click("drop_search");
    assert!(!post.desk.items(MAIL, "place").contains(&"noon".into()));
}

#[test]
fn an_answer_for_another_place_changes_nothing() {
    let mut post = post_with(&SharedStore::default(), None, |office| {
        office.rows[1].0 = MailPlace::Archive;
    });
    post.hold("list");
    post.choose("place", "Archive");
    post.write("search:0", "noon");
    post.choose("place", "Trash");
    post.let_go("list", 0);
    assert_eq!(post.subjects(), ["Lunch"], "still the old rows, and not those of the archive");
    post.open(0);
    assert!(!post.asked().contains(&MailAction::Open { thread: 1 }), "nor can they be opened");
    post.let_all_go();
    post.sees("Nothing here");
}

#[test]
fn an_answer_for_another_conversation_changes_nothing() {
    let mut post = post();
    post.hold("open");
    post.open(0);
    post.open(1);
    post.asked();
    post.let_go("open", 0);
    post.sees("Getting the letter…");
    assert_eq!(post.did(), [], "and it is not read either");
    post.let_go("open", 0);
    post.sees("ready.\"");
    post.click("close");
    post.open(0);
    post.click("close");
    post.let_go("open", 0);
    assert!(!post.has("close"), "it stays closed");
}

#[test]
fn news_come_into_the_list_and_onto_the_bar() {
    let mut post = post();
    let new = |office: &mut Office| {
        office.add(3, "Fresh", Vec::new());
        office.accounts[0].folders[0].unread = 2;
        office.row(3).clone()
    };
    let row = new(&mut post.office());
    post.news(MailNews::New { count: 1, rows: vec![row] });
    post.news(MailNews::Accounts);
    assert_eq!(post.subjects(), ["Lunch", "Boat", "Fresh"]);
    let quiet = Message::new(Actor::Human, MAIL, "os.minimize", json!({}));
    post.desk.os.dispatch(quiet).unwrap();
    assert_eq!(post.desk.os.desktop().news, [(MAIL.to_string(), 2)].into());
}

#[test]
fn a_problem_of_the_engine_is_said_and_nothing_is_lost() {
    let mut post = post();
    post.key("j");
    post.office().fails.push("change");
    post.key("e");
    post.sees("The disk is full");
    assert_eq!(post.subjects(), ["Lunch", "Boat"]);
    assert!(!post.has("undo") && !post.has("os.dismiss_error"));
}

#[test]
fn a_search_that_is_kept_shows_what_it_finds_everywhere() {
    let mut post = post_with(&SharedStore::default(), None, |office| {
        office.rows[0].0 = MailPlace::Trash;
    });
    post.choose("place", "Trash");
    post.write("search:0", "noon");
    post.asked();
    post.click("keep_search");
    let query = MailQuery { words: "noon".into(), ..MailQuery::default() };
    assert_eq!(lists(post.asked()), [(query, 0, 100)]);
    assert_eq!(post.subjects(), ["Lunch"]);
}
