//! Lists and searches, straight from the database.

use std::collections::BTreeSet;

use os_core::mail::{MailPlace, MailQuery};

use crate::mail::imap::flag;
use crate::mail::store::accounts::{self, NewFolder};
use crate::mail::store::letters::{Arrived, add};
use crate::mail::store::{Store, lists, row, shelves};
use crate::mail::tests::NOW;
use crate::mail::tools::read_letter;

fn store(folder: &std::path::Path) -> (Store, i64) {
    let store = Store::open(&folder.join("mail.db")).unwrap();
    let account = os_core::mail::MailAccount {
        id: "me".into(),
        address: "me@here.example".into(),
        ..Default::default()
    };
    let inbox = store.write(|db| {
        accounts::put(db, &account)?;
        let role = Some(os_core::mail::FolderRole::Inbox);
        let inbox = NewFolder { path: "INBOX".into(), name: "INBOX".into(), role };
        accounts::set_folders(db, "me", &[inbox])?;
        Ok(accounts::folders(db, "me")?[0].id)
    });
    (store, inbox.unwrap())
}

fn put(store: &Store, inbox: i64, letters: impl Iterator<Item = (u32, String)>) {
    let own = ["me@here.example".to_string()];
    store
        .write(|db| {
            let mut threads = BTreeSet::new();
            for (uid, raw) in letters {
                let flags = if uid % 10 == 0 { 0 } else { flag::READ };
                let arrived = Arrived {
                    account: "me",
                    folder: inbox,
                    uid: Some(uid),
                    flags,
                    at_ms: NOW - u64::from(uid) * 60_000,
                    size: raw.len() as u64,
                    bytes: raw.as_bytes(),
                    is_whole: true,
                };
                threads.insert(add(db, &own, &arrived, &read_letter(raw.as_bytes()), NOW)?.thread);
            }
            shelves::refresh_all(db, &threads)
        })
        .unwrap();
}

fn find(store: &Store, words: &str) -> Vec<String> {
    let query = MailQuery { words: words.into(), ..MailQuery::default() };
    let (total, rows) = store.read(|db| lists::list(db, &query, 0, 50, NOW)).unwrap();
    assert_eq!(total, rows.len());
    rows.into_iter().map(|row| row.subject).collect()
}

#[test]
fn a_search_finds_words_without_accents_and_filters() {
    let folder = tempfile::tempdir().unwrap();
    let (store, inbox) = store(folder.path());
    let letter = |id: &str, from: &str, subject: &str, more: &str, text: &str| {
        super::imap_server::letter(id, from, subject, more, text)
    };
    let all = [
        letter("1", "José Núñez <jose@a.example>", "Año nuevo", "", "La reunión es el lunes"),
        letter("2", "Ana <ana@b.example>", "Bericht", "X-File: a.pdf\r\n", "last week we met"),
        letter("3", "Shop <shop@c.example>", "Sale", "List-Unsubscribe: <x>\r\n", "week of last"),
    ];
    put(&store, inbox, (8..).zip(all));
    for (words, expected) in [
        ("reunion", vec!["Año nuevo"]),
        ("NUNEZ ano", vec!["Año nuevo"]),
        ("from:jose@a.example", vec!["Año nuevo"]),
        ("from:reunion", vec![]),
        ("\"last week\"", vec!["Bericht"]),
        ("last week -from:ana", vec!["Sale"]),
        ("has:file", vec!["Bericht"]),
        ("is:bulk", vec!["Sale"]),
        ("is:unread", vec!["Sale"]),
        ("-is:bulk week", vec!["Bericht"]),
        ("in:inbox beri", vec!["Bericht"]),
        ("in:trash beri", vec![]),
        ("after:2026-07-18 before:2026-07-21 lunes", vec!["Año nuevo"]),
        ("before:2026-07-18", vec![]),
        ("\" OR NEAR( *) AND : ^ week", vec![]),
    ] {
        assert_eq!(find(&store, words), expected, "{words}");
    }
}

#[test]
fn a_late_letter_joins_two_conversations() {
    let folder = tempfile::tempdir().unwrap();
    let (store, inbox) = store(folder.path());
    let letter = |id: &str, subject: &str, more: &str| {
        super::imap_server::letter(id, "Ana <ana@a.example>", subject, more, "x")
    };
    put(&store, inbox, [(1, letter("1", "Trip", "")), (2, letter("3", "Bus", ""))].into_iter());
    assert_eq!(find(&store, "x").len(), 2);
    put(&store, inbox, [(3, letter("2", "Trip", "References: <1> <3>\r\n"))].into_iter());
    assert_eq!(find(&store, "x").len(), 1);
}

/// Without this, the last changes can be missing after a power cut: a letter that has left would leave
/// again.
#[test]
fn every_change_is_on_the_disk_before_anything_follows_from_it() {
    let folder = tempfile::tempdir().unwrap();
    let store = Store::open(&folder.path().join("mail.db")).unwrap();
    let full = store.write(|db| row(db, "PRAGMA synchronous", [], |row| row.get::<_, i64>(0)));
    assert_eq!(full.unwrap(), Some(2));
}

/// Prints how long a page takes: `cargo test --release -p os-adapters --no-default-features mail::tests::lists
/// -- --ignored --nocapture`.
#[test]
#[ignore = "takes a minute"]
fn a_hundred_thousand_letters_are_fast() {
    let folder = tempfile::tempdir().unwrap();
    let (store, inbox) = store(folder.path());
    let began = std::time::Instant::now();
    let words = ["invoice", "meeting", "holiday", "project", "garden", "music", "travel"];
    for part in 0..100_u32 {
        let letters = (1..=1000).map(|number| {
            let uid = part * 1000 + number;
            let from = format!("Person {} <p{}@a.example>", uid % 500, uid % 500);
            let word = words[uid as usize % words.len()];
            let more = if uid % 3 == 0 {
                format!("References: <{}@x>\r\n", uid - 1)
            } else {
                String::new()
            };
            let text = format!(
                "Hello, the {word} number {uid} is here. {}",
                "Some more words. ".repeat(40)
            );
            (uid, super::imap_server::letter(&format!("{uid}@x"), &from, word, &more, &text))
        });
        put(&store, inbox, letters);
    }
    println!("stored in {:?}", began.elapsed());
    for (place, words, first) in [
        (MailPlace::Inbox, "", 0),
        (MailPlace::Inbox, "", 60_000),
        (MailPlace::All, "garden", 0),
        (MailPlace::All, "hello", 0),
        (MailPlace::All, "from:p42 inv", 0),
        (MailPlace::All, "is:unread", 0),
        (MailPlace::All, "h", 0),
    ] {
        let query = MailQuery { place, account: None, words: words.into() };
        let look = || store.read(|db| lists::list(db, &query, first, 50, NOW)).unwrap();
        look();
        let began = std::time::Instant::now();
        let (total, rows) = look();
        let time = began.elapsed();
        println!("{place:?} `{words}` from {first}: {} of {total} rows in {time:?}", rows.len());
    }
}
