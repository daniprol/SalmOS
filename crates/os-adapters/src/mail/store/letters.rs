//! Adds letters, and what the servers say about them later. A letter is here once, whatever the number of
//! folders that it is in.

use std::collections::BTreeSet;

use os_core::OsError;
use os_core::mail::{FolderRole, MailHint, Person, Reply};
use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};

use super::threads::{Newcomer, thread_for, topic};
use super::{integer, people, raws, reminders, row, rows, run, word};
use crate::mail::imap::flag;
use crate::mail::letters::read::ReadLetter;

mod keys;

pub use keys::{follow_new_id, identity, key_of, mark_of};

/// Clocks are not exact. A letter from further in the future wants to be on top for ever.
const MOST_AHEAD_MS: u64 = 10 * 60 * 1000;

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Receivers {
    pub to: Vec<Person>,
    pub cc: Vec<Person>,
}

/// A letter that is in a folder of the server.
pub struct Arrived<'a> {
    pub account: &'a str,
    pub folder: i64,
    /// `None` for one that SalmOS has just sent, until the server tells it.
    pub uid: Option<u32>,
    pub flags: u8,
    /// When it came to the server.
    pub at_ms: u64,
    pub size: u64,
    /// Its head or all of it.
    pub bytes: &'a [u8],
    pub is_whole: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Added {
    pub letter: i64,
    pub thread: i64,
    /// Nobody knew it before, in any folder.
    pub is_new: bool,
}

/// Keeps a letter, and where it is. The conversation needs a `shelves::refresh` afterwards.
pub fn add(
    db: &Connection,
    own: &[String],
    new: &Arrived,
    read: &ReadLetter,
    now_ms: u64,
) -> Result<Added, OsError> {
    let (key, known) = key_of(db, new.account, read, new.bytes)?;
    if let Some((letter, thread)) = known {
        place(db, letter, new, now_ms)?;
        return Ok(Added { letter, thread, is_new: false });
    }
    let head = &read.letter;
    let at_ms = time_of(head.at_ms, new.at_ms, now_ms);
    let receivers = head.to.iter().chain(&head.cc).map(|person| person.address.as_str()).collect();
    let newcomer = Newcomer {
        account: new.account,
        key: &key,
        references: &read.references,
        subject: &head.subject,
        at_ms,
        from: &head.from.address,
        receivers,
    };
    let thread = match keys::thread_of_copy(db, new.account, read)? {
        Some(thread) => thread,
        None => thread_for(db, &newcomer)?,
    };
    let is_own = own.contains(&head.from.address.to_lowercase());
    let receivers = Receivers { to: head.to.clone(), cc: head.cc.clone() };
    let has = |flag: u8| new.flags & flag != 0;
    run(
        db,
        "INSERT INTO letters (account, key, thread, at_ms, from_name, from_address, receivers,
            subject, topic, size, is_own, is_bulk, unread, starred, answered, mark)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16)",
        params![
            new.account,
            key,
            thread,
            integer(at_ms),
            head.from.name,
            head.from.address,
            serde_json::to_string(&receivers)?,
            head.subject,
            topic(&head.subject),
            integer(new.size),
            is_own,
            read.is_bulk,
            !has(flag::READ),
            has(flag::STAR),
            has(flag::ANSWERED),
            mark_of(read)
        ],
    )?;
    let letter = db.last_insert_rowid();
    place(db, letter, new, now_ms)?;
    index(db, letter, read)?;
    if new.is_whole {
        set_text(db, letter, new.bytes, read)?;
    }
    // A machine that says "I am on holiday" has answered nothing.
    if !is_own && !read.is_automatic && !is_spam(db, new.folder)? {
        reminders::note_answer(db, letter, &read.references)?;
    }
    Ok(Added { letter, thread, is_new: true })
}

fn is_spam(db: &Connection, folder: i64) -> Result<bool, OsError> {
    let sql = "SELECT 1 FROM folders WHERE id = ?1 AND role = ?2";
    Ok(row(db, sql, params![folder, word(FolderRole::Spam)], |_| Ok(()))?.is_some())
}

/// Keeps the people in a letter, for the start of an address. Only for letters that nobody knew.
pub fn note_people(
    db: &Connection,
    account: &str,
    own: &[String],
    read: &ReadLetter,
    now_ms: u64,
) -> Result<(), OsError> {
    let head = &read.letter;
    let at_ms = time_of(head.at_ms, 0, now_ms);
    if own.contains(&head.from.address.to_lowercase()) {
        for person in head.to.iter().chain(&head.cc) {
            people::note(db, account, own, person, true, at_ms)?;
        }
    } else if !read.is_bulk {
        people::note(db, account, own, &head.from, false, at_ms)?;
    }
    Ok(())
}

/// The sender says when they wrote it, but not everybody has a good clock or good intentions.
fn time_of(written: u64, arrived: u64, now_ms: u64) -> u64 {
    let latest = if arrived > 0 { arrived } else { now_ms };
    if written == 0 || written > latest + MOST_AHEAD_MS { latest } else { written }
}

/// Keeps where a letter is.
fn place(db: &Connection, letter: i64, new: &Arrived, now_ms: u64) -> Result<(), OsError> {
    let sql = "UPDATE places SET uid = ?3, flags = ?4 WHERE id =
        (SELECT id FROM places WHERE letter = ?1 AND folder = ?2 AND uid IS NULL LIMIT 1)";
    if new.uid.is_some() && run(db, sql, params![letter, new.folder, new.uid, new.flags])? > 0 {
        return Ok(());
    }
    run(
        db,
        "INSERT INTO places (letter, folder, uid, flags, since_ms) VALUES (?1, ?2, ?3, ?4, ?5)
         ON CONFLICT (folder, uid) DO UPDATE SET letter = excluded.letter, flags = excluded.flags",
        params![letter, new.folder, new.uid, new.flags, integer(now_ms)],
    )
    .map(|_| ())
}

/// Keeps the whole letter, and all that only its text can tell.
pub fn set_text(
    db: &Connection,
    letter: i64,
    raw: &[u8],
    read: &ReadLetter,
) -> Result<(), OsError> {
    raws::put(db, letter, raw)?;
    index(db, letter, read)?;
    let hint = read.hint.clone().map(|hint| match hint {
        MailHint::File { file, name, .. } => MailHint::File { letter, file, name },
        MailHint::Invite { .. } => MailHint::Invite { letter },
        other => other,
    });
    run(
        db,
        "UPDATE letters SET start = ?2, has_files = ?3, is_bulk = ?4, hint = ?5 WHERE id = ?1",
        params![
            letter,
            read.start,
            !read.letter.files.is_empty(),
            read.is_bulk,
            hint.map(|hint| serde_json::to_string(&hint)).transpose()?
        ],
    )
    .map(|_| ())
}

fn index(db: &Connection, letter: i64, read: &ReadLetter) -> Result<(), OsError> {
    let head = &read.letter;
    let words = |people: &[Person]| {
        let words = people.iter().map(|person| format!("{} {}", person.name, person.address));
        words.collect::<Vec<_>>().join("\n")
    };
    run(db, "DELETE FROM words WHERE rowid = ?1", [letter])?;
    run(
        db,
        "INSERT INTO words (rowid, sender, receivers, copies, subject, text)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![
            letter,
            words(std::slice::from_ref(&head.from)),
            words(&head.to),
            words(&head.cc),
            head.subject,
            read.text
        ],
    )
    .map(|_| ())
}

pub fn thread_of(db: &Connection, letter: i64) -> Result<Option<i64>, OsError> {
    row(db, "SELECT thread FROM letters WHERE id = ?1", [letter], |row| row.get(0))
}

pub fn account_of(db: &Connection, letter: i64) -> Result<Option<String>, OsError> {
    row(db, "SELECT account FROM letters WHERE id = ?1", [letter], |row| row.get(0))
}

pub fn set_reply(db: &Connection, letter: i64, reply: Option<Reply>) -> Result<(), OsError> {
    let sql = "UPDATE letters SET reply = ?2 WHERE id = ?1";
    run(db, sql, params![letter, reply.map(word)]).map(|_| ())
}

/// Forgets letters that are in no folder anymore, unless the server has something to do with them yet.
pub fn drop_lost(db: &Connection, account: &str) -> Result<BTreeSet<i64>, OsError> {
    let lost = rows(
        db,
        "SELECT id, thread FROM letters WHERE account = ?1
         AND NOT EXISTS (SELECT 1 FROM places WHERE letter = letters.id)
         AND NOT EXISTS (SELECT 1 FROM tasks WHERE letter = letters.id)",
        [account],
        |row| Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?)),
    )?;
    for (letter, _) in &lost {
        forget(db, *letter)?;
    }
    Ok(lost.into_iter().map(|(_, thread)| thread).collect())
}

pub fn forget(db: &Connection, letter: i64) -> Result<(), OsError> {
    for sql in [
        "DELETE FROM words WHERE rowid = ?1",
        "DELETE FROM raws WHERE letter = ?1",
        "DELETE FROM places WHERE letter = ?1",
        "DELETE FROM reminders WHERE letter = ?1",
        "DELETE FROM letters WHERE id = ?1",
    ] {
        run(db, sql, [letter])?;
    }
    Ok(())
}
