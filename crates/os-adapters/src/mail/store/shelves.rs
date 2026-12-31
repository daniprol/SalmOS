//! Which lists show a conversation, and where in them. It is prepared here whenever something about a
//! conversation changes, so that even a list with a hundred thousand of them is only read from an index.

use std::collections::{BTreeMap, BTreeSet};

use os_core::OsError;
use os_core::mail::{FolderRole, MailPlace};
use rusqlite::{Connection, params};

use super::threads::ThreadInfo;
use super::{from_word, integer, reminders, rows, run, unsigned};

pub const INBOX: i64 = -1;
pub const STARRED: i64 = -2;
pub const SNOOZED: i64 = -3;
pub const SENT: i64 = -4;
pub const ARCHIVE: i64 = -5;
pub const SPAM: i64 = -6;
pub const TRASH: i64 = -7;
pub const ALL: i64 = -8;

/// The bits of `letters.seen_in`.
pub mod bit {
    pub const INBOX: i64 = 1;
    pub const ARCHIVE: i64 = 2;
    pub const SENT: i64 = 4;
    pub const DRAFTS: i64 = 8;
    pub const SPAM: i64 = 16;
    pub const TRASH: i64 = 32;
    pub const ALL: i64 = 64;
    pub const OTHER: i64 = 128;
    /// A letter that is in one of these is worth to be shown everywhere.
    pub const KEPT: i64 = INBOX | ARCHIVE | SENT | ALL | OTHER;
}

/// The list for a place. `None` for the ones that are made of drafts.
pub fn shelf(place: MailPlace) -> Option<i64> {
    Some(match place {
        MailPlace::Inbox => INBOX,
        MailPlace::Starred => STARRED,
        MailPlace::Snoozed => SNOOZED,
        MailPlace::Sent => SENT,
        MailPlace::Archive => ARCHIVE,
        MailPlace::Spam => SPAM,
        MailPlace::Trash => TRASH,
        MailPlace::All => ALL,
        MailPlace::Folder(id) => id,
        MailPlace::Drafts | MailPlace::Outbox => return None,
    })
}

pub fn bit_of(role: Option<FolderRole>) -> i64 {
    match role {
        Some(FolderRole::Inbox) => bit::INBOX,
        Some(FolderRole::Archive) => bit::ARCHIVE,
        Some(FolderRole::Sent) => bit::SENT,
        Some(FolderRole::Drafts) => bit::DRAFTS,
        Some(FolderRole::Spam) => bit::SPAM,
        Some(FolderRole::Trash) => bit::TRASH,
        Some(FolderRole::All) => bit::ALL,
        None => bit::OTHER,
    }
}

struct Seen {
    at_ms: u64,
    unread: bool,
    starred: bool,
    /// Its `seen_in` as it was before, to write only what changed.
    before: i64,
    folders: Vec<InFolder>,
}

/// A folder that a letter is in, and its bit of `letters.seen_in`.
struct InFolder {
    folder: i64,
    bit: i64,
}

pub fn refresh_all(db: &Connection, threads: &BTreeSet<i64>) -> Result<(), OsError> {
    threads.iter().try_for_each(|thread| refresh(db, *thread))
}

/// Puts a conversation into the lists that show it now. One without letters is gone.
pub fn refresh(db: &Connection, thread: i64) -> Result<(), OsError> {
    let mut letters: BTreeMap<i64, Seen> = BTreeMap::new();
    let sql = "SELECT id, at_ms, unread, starred, seen_in FROM letters WHERE thread = ?1";
    let found = rows(db, sql, [thread], |row| {
        let folders = Vec::new();
        let (at_ms, unread, starred) = (unsigned(row, 1)?, row.get(2)?, row.get(3)?);
        Ok((row.get::<_, i64>(0)?, Seen { at_ms, unread, starred, before: row.get(4)?, folders }))
    })?;
    letters.extend(found);
    run(db, "DELETE FROM shelves WHERE thread = ?1", [thread])?;
    let Some(info) = ThreadInfo::read(db, thread)? else { return Ok(()) };
    if letters.is_empty() {
        run(db, "DELETE FROM known_ids WHERE thread = ?1", [thread])?;
        run(db, "DELETE FROM joined WHERE thread = ?1", [thread])?;
        return run(db, "DELETE FROM threads WHERE id = ?1", [thread]).map(|_| ());
    }
    let places = rows(
        db,
        "SELECT p.letter, p.folder, f.role FROM letters l
         JOIN places p ON p.letter = l.id JOIN folders f ON f.id = p.folder
         WHERE l.thread = ?1",
        [thread],
        |row| {
            let role = row.get::<_, Option<String>>(2)?.and_then(|role| from_word(&role));
            Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?, bit_of(role)))
        },
    )?;
    for (letter, folder, bit) in places {
        if let Some(letter) = letters.get_mut(&letter) {
            letter.folders.push(InFolder { folder, bit });
        }
    }
    for (id, letter) in &letters {
        let bits = bits(letter);
        if bits != letter.before {
            run(db, "UPDATE letters SET seen_in = ?2 WHERE id = ?1", params![id, bits])?;
        }
    }
    let mut places = places_of(&letters, info.snoozed_ms, info.back_ms);
    let reminder = reminders::of_thread(db, thread)?.into_iter().next();
    // What the person put away until another day stays away until then.
    let is_away = info.snoozed_ms.is_some();
    if let Some((latest, unread)) = places.get(&ALL).copied()
        && let Some(reminder) = reminder.filter(|it| !it.is_back || !is_away)
    {
        for (place, due_ms) in reminders::places(db, &info.account, reminder)? {
            let at_ms = if reminder.is_back { latest.max(due_ms) } else { due_ms };
            let known = places.entry(place).or_insert((at_ms, unread));
            known.0 = if reminder.is_back { known.0.max(at_ms) } else { known.0.min(at_ms) };
        }
    }
    for (place, (at_ms, unread)) in places {
        run(
            db,
            "INSERT INTO shelves (place, thread, account, at_ms, unread)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![place, thread, info.account, at_ms, unread],
        )?;
    }
    Ok(())
}

fn bits(letter: &Seen) -> i64 {
    let mut all = 0;
    for in_folder in &letter.folders {
        all |= in_folder.bit;
    }
    all
}

/// The lists, each with the time of the latest letter and whether something there is unread.
fn places_of(
    letters: &BTreeMap<i64, Seen>,
    snoozed_ms: Option<i64>,
    back_ms: Option<i64>,
) -> BTreeMap<i64, (i64, bool)> {
    let mut places: BTreeMap<i64, (i64, bool)> = BTreeMap::new();
    let in_inbox = letters.values().any(|letter| bits(letter) & bit::INBOX != 0);
    let kept = letters.values().filter(|letter| bits(letter) & bit::KEPT != 0);
    let latest = integer(kept.map(|letter| letter.at_ms).max().unwrap_or(0));
    for letter in letters.values() {
        let at_ms = integer(letter.at_ms);
        let bits = bits(letter);
        let mut add = |place: i64, at_ms: i64| {
            let known = places.entry(place).or_insert((at_ms, false));
            known.0 = known.0.max(at_ms);
            known.1 |= letter.unread;
        };
        for InFolder { folder, bit } in &letter.folders {
            match (*bit, snoozed_ms) {
                (bit::INBOX, Some(until)) => add(SNOOZED, until),
                (bit::INBOX, None) => {
                    let at_ms = latest.max(back_ms.unwrap_or(0));
                    add(INBOX, at_ms);
                    add(*folder, at_ms);
                }
                (bit::ARCHIVE | bit::ALL | bit::OTHER, _) => add(*folder, latest),
                _ => add(*folder, at_ms),
            }
        }
        let is_in = |wanted: i64| bits & wanted != 0;
        if is_in(bit::SENT) {
            add(SENT, at_ms);
        }
        if is_in(bit::SPAM) {
            add(SPAM, at_ms);
        }
        if is_in(bit::TRASH) {
            add(TRASH, at_ms);
        }
        if is_in(bit::KEPT) {
            add(ALL, latest);
            if letter.starred {
                add(STARRED, latest);
            }
        }
        // Gmail has no folder for the archive. There it is what is only in `All Mail`.
        let is_only_in_all = is_in(bit::ALL) && !in_inbox && !is_in(bit::SENT | bit::DRAFTS);
        if is_in(bit::ARCHIVE) || is_only_in_all {
            add(ARCHIVE, latest);
        }
    }
    places
}
