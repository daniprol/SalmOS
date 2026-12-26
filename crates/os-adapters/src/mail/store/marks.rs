//! What is known about a single letter: its flags, and the folders where it is. Nothing here tells the
//! server, but for what [`mark_answered`] and [`wake`] do on behalf of the person.

use os_core::OsError;
use os_core::mail::MailChange;
use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};

use super::changes::change;
use super::shelves::{self, bit, bit_of};
use super::tasks::{self, Kind, Task};
use super::{integer, letters, row, rows, run};
use crate::mail::imap::flag;

/// Where a letter is.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Spot {
    pub folder: i64,
    pub uid: Option<u32>,
    pub flags: u8,
    pub bit: i64,
}

/// Where a letter is, for changes and for undoing them.
pub fn spots(db: &Connection, letter: i64) -> Result<Vec<Spot>, OsError> {
    rows(
        db,
        "SELECT p.folder, p.uid, p.flags, f.role FROM places p JOIN folders f ON f.id = p.folder
         WHERE p.letter = ?1 ORDER BY p.id",
        [letter],
        |row| {
            let role = row.get::<_, Option<String>>(3)?.and_then(|role| super::from_word(&role));
            let (folder, uid, flags) = (row.get(0)?, row.get(1)?, row.get(2)?);
            Ok(Spot { folder, uid, flags, bit: bit_of(role) })
        },
    )
}

/// What the server calls a flag.
pub fn flag_name(flag: u8) -> &'static str {
    match flag {
        flag::READ => "\\Seen",
        flag::STAR => "\\Flagged",
        _ => "\\Answered",
    }
}

/// Only here, not on the server.
pub fn set_flag(db: &Connection, letter: i64, flag: u8, set: bool) -> Result<(), OsError> {
    set_letter_flag(db, letter, flag, set)?;
    let sql = if set {
        "UPDATE places SET flags = flags | ?2 WHERE letter = ?1"
    } else {
        "UPDATE places SET flags = flags & ~?2 WHERE letter = ?1"
    };
    run(db, sql, params![letter, flag]).map(|_| ())
}

/// The server says that these are the flags of a letter in one of its folders. Only what is not as it
/// was there before counts, because copies in two folders can have different ones.
pub fn set_flags_of_server(
    db: &Connection,
    letter: i64,
    folder: i64,
    uid: u32,
    flags: u8,
) -> Result<(), OsError> {
    let sql = "SELECT flags FROM places WHERE folder = ?1 AND uid = ?2";
    let before = row(db, sql, params![folder, uid], |row| row.get::<_, u8>(0))?.unwrap_or(flags);
    for bit in [flag::READ, flag::STAR, flag::ANSWERED] {
        if (before ^ flags) & bit != 0 {
            set_letter_flag(db, letter, bit, flags & bit != 0)?;
        }
    }
    let sql = "UPDATE places SET flags = ?3 WHERE folder = ?1 AND uid = ?2";
    run(db, sql, params![folder, uid, flags]).map(|_| ())
}

fn set_letter_flag(db: &Connection, letter: i64, flag: u8, set: bool) -> Result<(), OsError> {
    let (sql, value) = match flag {
        flag::READ => ("UPDATE letters SET unread = ?2 WHERE id = ?1", !set),
        flag::STAR => ("UPDATE letters SET starred = ?2 WHERE id = ?1", set),
        _ => ("UPDATE letters SET answered = ?2 WHERE id = ?1", set),
    };
    run(db, sql, params![letter, value]).map(|_| ())
}

pub fn set_snooze(
    db: &Connection,
    thread: i64,
    until: Option<i64>,
    back: Option<i64>,
) -> Result<(), OsError> {
    let sql = "UPDATE threads SET snoozed_ms = ?2, back_ms = ?3 WHERE id = ?1";
    run(db, sql, params![thread, until, back]).map(|_| ())
}

pub fn remove_place(db: &Connection, letter: i64, folder: i64) -> Result<(), OsError> {
    let sql = "DELETE FROM places WHERE letter = ?1 AND folder = ?2";
    run(db, sql, params![letter, folder]).map(|_| ())
}

pub fn add_place(
    db: &Connection,
    letter: i64,
    folder: i64,
    uid: Option<u32>,
    flags: u8,
    now_ms: u64,
) -> Result<(), OsError> {
    let sql =
        "INSERT INTO places (letter, folder, uid, flags, since_ms) VALUES (?1, ?2, ?3, ?4, ?5)
         ON CONFLICT (folder, uid) DO NOTHING";
    run(db, sql, params![letter, folder, uid, flags, integer(now_ms)]).map(|_| ())
}

/// Conversations that come back from snoozing now, on top of the inbox and unread. Returns them.
pub fn wake(db: &Connection, now_ms: u64) -> Result<Vec<i64>, OsError> {
    let sql = "SELECT id, snoozed_ms FROM threads WHERE snoozed_ms <= ?1 ORDER BY snoozed_ms";
    let due =
        rows(db, sql, [integer(now_ms)], |row| Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?)))?;
    let mut back = Vec::new();
    for (thread, at) in due {
        set_snooze(db, thread, None, Some(at))?;
        let sql = "SELECT 1 FROM letters WHERE thread = ?1 AND seen_in & ?2 != 0 LIMIT 1";
        // Somebody can have moved it on another computer.
        if row(db, sql, [thread, bit::INBOX], |_| Ok(()))?.is_some() {
            let undo = change(db, &[thread], &MailChange::Read(false), None, now_ms)?;
            run(db, "DELETE FROM changes WHERE id = ?1", [undo])?;
            back.push(thread);
        }
        shelves::refresh(db, thread)?;
    }
    Ok(back)
}

/// Marks a letter that was answered or passed on, here and on the server.
pub fn mark_answered(db: &Connection, letter: i64, flags: &str) -> Result<(), OsError> {
    let Some(account) = letters::account_of(db, letter)? else { return Ok(()) };
    if flags == flag_name(flag::ANSWERED) {
        set_flag(db, letter, flag::ANSWERED, true)?;
    }
    if let Some(spot) = spots(db, letter)?.first() {
        let flags = flags.into();
        let task = Task { flags, ..Task::new(letter, Kind::Mark, spot.folder, spot.uid) };
        tasks::add(db, &account, None, &task)?;
    }
    Ok(())
}
