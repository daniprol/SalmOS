//! Which letter is which. A letter is known by its `Message-ID`, but anybody can write one that is taken,
//! and some programs give all their letters the same. So who wrote it, when and what about count too.

use aws_lc_rs::digest::{SHA256, digest};
use base64::Engine;
use base64::prelude::BASE64_URL_SAFE_NO_PAD;
use os_core::OsError;
use rusqlite::{Connection, params};

use super::MOST_AHEAD_MS;
use crate::mail::letters::read::ReadLetter;
use crate::mail::store::{integer, row, run, threads, unsigned};

/// The key of a letter without an id starts like this.
const NO_ID: &str = "hash:";
/// The number of a letter and the one of its conversation.
type Known = (i64, i64);

/// What the server can find a letter by.
pub struct Identity {
    /// `None` when it has none.
    pub message_id: Option<String>,
    /// See [`mark_of`].
    pub mark: String,
    pub size: u64,
    pub at_ms: u64,
}

/// The key of a letter, and the letter that is here with it. A key is the id, or a hash of the head when
/// there is none. When another letter has the id already, a space and the [`mark_of`] follow it.
pub fn key_of(
    db: &Connection,
    account: &str,
    read: &ReadLetter,
    bytes: &[u8],
) -> Result<(String, Option<Known>), OsError> {
    let plain = if read.message_id.is_empty() {
        let end = bytes.windows(4).position(|end| end == b"\r\n\r\n").unwrap_or(bytes.len());
        format!("{NO_ID}{}", hash(&bytes[..end]))
    } else {
        read.message_id.clone()
    };
    let mark = mark_of(read);
    let marked = format!("{plain} {mark}");
    let sql = "SELECT id, thread FROM letters
         WHERE account = ?1 AND key IN (?2, ?3) AND mark = ?4 LIMIT 1";
    let known = params![account, plain, marked, mark];
    if let Some(known) = row(db, sql, known, |row| Ok((row.get(0)?, row.get(1)?)))? {
        return Ok((plain, Some(known)));
    }
    let sql = "SELECT 1 FROM letters WHERE account = ?1 AND key = ?2";
    let is_taken = row(db, sql, [account, &plain], |_| Ok(()))?.is_some();
    Ok((if is_taken { marked } else { plain }, None))
}

/// A hash of who wrote a letter, when and what about.
pub fn mark_of(read: &ReadLetter) -> String {
    let head = &read.letter;
    let from = head.from.address.to_lowercase();
    hash(format!("{from}\n{}\n{}", head.at_ms, head.subject).as_bytes())
}

fn hash(bytes: &[u8]) -> String {
    BASE64_URL_SAFE_NO_PAD.encode(digest(&SHA256, bytes))
}

pub fn identity(db: &Connection, letter: i64) -> Result<Option<Identity>, OsError> {
    let sql = "SELECT key, mark, size, at_ms FROM letters WHERE id = ?1";
    row(db, sql, [letter], |row| {
        let key: String = row.get(0)?;
        let id = key.split(' ').next().filter(|id| !id.starts_with(NO_ID));
        let (mark, size, at_ms) = (row.get(1)?, unsigned(row, 2)?, unsigned(row, 3)?);
        Ok(Identity { message_id: id.map(String::from), mark, size, at_ms })
    })
}

/// The conversation of another letter with the same id, if this one looks like a copy of it: a mailing
/// list changes the start of the subject.
pub fn thread_of_copy(
    db: &Connection,
    account: &str,
    read: &ReadLetter,
) -> Result<Option<i64>, OsError> {
    let sql = "SELECT thread, topic FROM letters WHERE account = ?1 AND key = ?2";
    let other = row(db, sql, [account, &read.message_id], |row| {
        Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))
    })?;
    let topic = threads::topic(&read.letter.subject);
    let is_copy = |known: &str| {
        !topic.is_empty()
            && !known.is_empty()
            && (topic.ends_with(known) || known.ends_with(&topic))
    };
    Ok(other.filter(|(_, known)| is_copy(known)).map(|(thread, _)| thread))
}

/// Outlook gives letters a new id when it sends them, or another time. Finds the one here that is the
/// same, and lets it have both ids.
pub fn follow_new_id(
    db: &Connection,
    account: &str,
    folder: i64,
    read: &ReadLetter,
    bytes: &[u8],
) -> Result<(), OsError> {
    let (key, known) = key_of(db, account, read, bytes)?;
    if known.is_some() {
        return Ok(());
    }
    let same = row(
        db,
        "SELECT l.id, l.thread, l.key FROM places p JOIN letters l ON l.id = p.letter
         WHERE p.folder = ?1 AND p.uid IS NULL AND l.is_own = 1
            AND (l.key = ?2 OR l.subject = ?3 AND ABS(l.at_ms - ?4) < ?5)
         ORDER BY l.key != ?2 LIMIT 1",
        params![
            folder,
            read.message_id,
            read.letter.subject,
            integer(read.letter.at_ms),
            integer(MOST_AHEAD_MS)
        ],
        |row| Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?, row.get::<_, String>(2)?)),
    )?;
    let Some((letter, thread, before)) = same else { return Ok(()) };
    let key = if before == read.message_id { before } else { key };
    let sql = "UPDATE letters SET key = ?2, mark = ?3 WHERE id = ?1";
    run(db, sql, params![letter, key, mark_of(read)])?;
    threads::remember_id(db, account, &key, thread)
}
