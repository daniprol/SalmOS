//! Letters of the person that should come back when nobody answers them. Only this computer knows of it, and nothing
//! writes to anybody: the person sends the reminder.
//!
//! An answer ends the wait at the moment when it arrives, see [`note_answer`].

use os_core::OsError;
use os_core::mail::{FolderRole, MailChange};
use rusqlite::{Connection, params};

use super::changes::change;
use super::shelves::{self, INBOX, SNOOZED, bit};
use super::{accounts, integer, row, rows, run};

/// The clocks of two servers are not the same.
const CLOCKS_MS: i64 = 10 * 60 * 1000;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Reminder {
    pub letter: i64,
    pub due_ms: i64,
    /// Nobody answered in time, so the conversation is in the inbox.
    pub is_back: bool,
}

/// One whose day has come.
pub struct Due {
    pub reminder: Reminder,
    pub thread: i64,
    pub account: String,
}

/// Those of a conversation, first the one that counts.
pub fn of_thread(db: &Connection, thread: i64) -> Result<Vec<Reminder>, OsError> {
    let sql =
        "SELECT r.letter, r.due_ms, r.is_back FROM letters l JOIN reminders r ON r.letter = l.id
         WHERE l.thread = ?1 ORDER BY r.is_back DESC, r.due_ms";
    rows(db, sql, [thread], |row| {
        Ok(Reminder { letter: row.get(0)?, due_ms: row.get(1)?, is_back: row.get(2)? })
    })
}

pub fn of_letter(db: &Connection, letter: i64) -> Result<Option<Reminder>, OsError> {
    let sql = "SELECT due_ms, is_back FROM reminders WHERE letter = ?1";
    row(db, sql, [letter], |row| Ok(Reminder { letter, due_ms: row.get(0)?, is_back: row.get(1)? }))
}

pub fn put(db: &Connection, reminder: Reminder) -> Result<(), OsError> {
    let Reminder { letter, due_ms, is_back } = reminder;
    let sql = "INSERT OR REPLACE INTO reminders (letter, due_ms, is_back) VALUES (?1, ?2, ?3)";
    run(db, sql, params![letter, due_ms, is_back]).map(|_| ())
}

pub fn remove(db: &Connection, letter: i64) -> Result<(), OsError> {
    run(db, "DELETE FROM reminders WHERE letter = ?1", [letter]).map(|_| ())
}

/// The person has sent another letter there. It can be the reminder, and it can have a day of its own.
pub fn follow_sent(
    db: &Connection,
    thread: i64,
    letter: i64,
    due_ms: Option<u64>,
) -> Result<(), OsError> {
    for old in of_thread(db, thread)? {
        if old.is_back || due_ms.is_some() {
            remove(db, old.letter)?;
        }
    }
    let new = due_ms.map(|at| Reminder { letter, due_ms: integer(at), is_back: false });
    new.map_or(Ok(()), |new| put(db, new))
}

/// Somebody else wrote a letter in the conversation, so nobody has to be reminded of what came before it. An old
/// letter that is only found now is no answer. One that names the letter is always one, also when the clock of this
/// computer is wrong.
pub fn note_answer(db: &Connection, letter: i64, names: &[String]) -> Result<(), OsError> {
    let sql = "DELETE FROM reminders WHERE letter IN (
         SELECT own.id FROM letters answer JOIN letters own ON own.thread = answer.thread
         WHERE answer.id = ?1 AND own.id != answer.id 
           AND (answer.at_ms >= own.at_ms - ?2 OR own.key IN (SELECT value FROM json_each(?3))))";
    run(db, sql, params![letter, CLOCKS_MS, serde_json::to_string(names)?]).map(|_| ())
}

/// Those that wait and whose day has come.
pub fn due(db: &Connection, now_ms: u64) -> Result<Vec<Due>, OsError> {
    let sql = "SELECT r.letter, r.due_ms, l.thread, l.account
         FROM reminders r JOIN letters l ON l.id = r.letter
         WHERE r.is_back = 0 AND r.due_ms <= ?1 ORDER BY r.due_ms";
    rows(db, sql, [integer(now_ms)], |row| {
        let reminder = Reminder { letter: row.get(0)?, due_ms: row.get(1)?, is_back: false };
        Ok(Due { reminder, thread: row.get(2)?, account: row.get(3)? })
    })
}

/// The next day that has not come yet.
pub fn next_time(db: &Connection, now_ms: u64) -> Result<Option<u64>, OsError> {
    let sql = "SELECT MIN(due_ms) FROM reminders WHERE is_back = 0 AND due_ms > ?1";
    let next = row(db, sql, [integer(now_ms)], |row| row.get::<_, Option<i64>>(0))?.flatten();
    Ok(next.and_then(|at| u64::try_from(at).ok()))
}

/// Brings the conversation back, on top of the inbox and unread. Not when the person threw the letter away.
pub fn bring_back(db: &Connection, due: &Due, now_ms: u64) -> Result<(), OsError> {
    let sql = "SELECT 1 FROM letters WHERE id = ?1 AND seen_in & ?2 != 0";
    if row(db, sql, [due.reminder.letter, bit::KEPT], |_| Ok(()))?.is_none() {
        return remove(db, due.reminder.letter);
    }
    put(db, Reminder { is_back: true, ..due.reminder })?;
    let undo = change(db, &[due.thread], &MailChange::Read(false), None, now_ms)?;
    run(db, "DELETE FROM changes WHERE id = ?1", [undo])?;
    shelves::refresh(db, due.thread)
}

/// Where the conversation shows because of this, and since when: among all that comes back later, or in the inbox.
pub fn places(
    db: &Connection,
    account: &str,
    reminder: Reminder,
) -> Result<Vec<(i64, i64)>, OsError> {
    if !reminder.is_back {
        return Ok(vec![(SNOOZED, reminder.due_ms)]);
    }
    let inbox = accounts::with_role(db, account, FolderRole::Inbox)?;
    let places = [INBOX].into_iter().chain(inbox.map(|inbox| inbox.id));
    Ok(places.map(|place| (place, reminder.due_ms)).collect())
}
