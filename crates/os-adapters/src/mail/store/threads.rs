//! Puts letters into conversations: by the letters that they name, and only with care by their subject.
//! A letter that comes late can show that two conversations are one.

use os_core::OsError;
use rusqlite::{Connection, params};

use super::{integer, row, rows, run};

/// Some programs name every letter of years. The first ones and the last ones are enough.
const MOST_REFERENCES: usize = 40;
/// An answer that names no letter belongs to one with its subject only this long.
const TOPIC_LASTS_MS: u64 = 14 * 24 * 60 * 60 * 1000;
/// What programs put before the subject of an answer, in the languages of SalmOS and a few more.
const ANSWERS: [&str; 16] = [
    "re", "aw", "rv", "r", "rif", "res", "ré", "sv", "antw", "fwd", "fw", "wg", "tr", "enc", "i",
    "vs",
];

/// What the conversations need to know about a new letter.
pub struct Newcomer<'a> {
    pub account: &'a str,
    pub key: &'a str,
    pub references: &'a [String],
    pub subject: &'a str,
    pub at_ms: u64,
    pub from: &'a str,
    pub receivers: Vec<&'a str>,
}

/// What a conversation keeps besides its letters, the columns of `threads`.
pub struct ThreadInfo {
    pub account: String,
    /// Away from the inbox until then.
    pub snoozed_ms: Option<i64>,
    /// When it came back from being snoozed, to be on top.
    pub back_ms: Option<i64>,
    /// What the small model suggested (an `os_core::mail::HintAction`), or empty for nothing.
    pub suggested: String,
    /// The letter that was the latest when it suggested it.
    pub suggested_for: Option<i64>,
}

impl ThreadInfo {
    /// `None` when the conversation is gone.
    pub fn read(db: &Connection, thread: i64) -> Result<Option<ThreadInfo>, OsError> {
        let sql = "SELECT account, snoozed_ms, back_ms, suggested, suggested_for FROM threads
             WHERE id = ?1";
        row(db, sql, [thread], |row| {
            Ok(ThreadInfo {
                account: row.get(0)?,
                snoozed_ms: row.get(1)?,
                back_ms: row.get(2)?,
                suggested: row.get::<_, Option<String>>(3)?.unwrap_or_default(),
                suggested_for: row.get(4)?,
            })
        })
    }
}

/// The conversation of a new letter: one that is there, or a new one.
pub fn thread_for(db: &Connection, new: &Newcomer) -> Result<i64, OsError> {
    let count = new.references.len();
    let named = new.references.iter().enumerate();
    let named = named.filter(|(at, _)| *at < 5 || at + MOST_REFERENCES > count + 5);
    let ids: Vec<&str> = std::iter::once(new.key).chain(named.map(|(_, id)| id.as_str())).collect();
    let mut found: Vec<i64> = Vec::new();
    for id in &ids {
        let sql = "SELECT thread FROM known_ids WHERE account = ?1 AND id = ?2";
        let thread = row(db, sql, params![new.account, id], |row| row.get::<_, i64>(0))?;
        found.extend(thread.filter(|thread| !found.contains(thread)));
    }
    if found.is_empty() && new.references.is_empty() {
        found.extend(by_topic(db, new)?);
    }
    found.sort_unstable();
    let thread = match found.split_first() {
        Some((thread, others)) => {
            others.iter().try_for_each(|other| join(db, *other, *thread))?;
            *thread
        }
        None => {
            run(db, "INSERT INTO threads (account) VALUES (?1)", [new.account])?;
            db.last_insert_rowid()
        }
    };
    for id in &ids {
        remember_id(db, new.account, id, thread)?;
    }
    Ok(thread)
}

/// Another name of a letter. Outlook gives the letters that one sends a new one.
pub fn remember_id(db: &Connection, account: &str, id: &str, thread: i64) -> Result<(), OsError> {
    let sql = "INSERT INTO known_ids (account, id, thread) VALUES (?1, ?2, ?3)
         ON CONFLICT (account, id) DO UPDATE SET thread = excluded.thread
         WHERE thread IS NOT excluded.thread";
    run(db, sql, params![account, id, thread]).map(|_| ())
}

/// An answer without the name of the letter that it answers, as some programs write them. It has to begin
/// with `Re:`, be soon, and be from somebody who was in the conversation.
fn by_topic(db: &Connection, new: &Newcomer) -> Result<Option<i64>, OsError> {
    let topic = topic(new.subject);
    if topic.is_empty() || topic.len() == new.subject.trim().to_lowercase().len() {
        return Ok(None);
    }
    let candidates = rows(
        db,
        "SELECT thread, from_address, receivers FROM letters
         WHERE account = ?1 AND topic = ?2 AND at_ms BETWEEN ?3 AND ?4
         ORDER BY at_ms DESC LIMIT 20",
        params![
            new.account,
            topic,
            integer(new.at_ms.saturating_sub(TOPIC_LASTS_MS)),
            integer(new.at_ms)
        ],
        |row| Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?, row.get::<_, String>(2)?)),
    )?;
    let from = new.from.to_lowercase();
    let was_there = |(_, sender, receivers): &(i64, String, String)| {
        let sender = sender.to_lowercase();
        let has_got = receivers.to_lowercase().contains(&format!("\"{from}\""));
        let is_answered = new.receivers.iter().any(|it| it.to_lowercase() == sender);
        !from.is_empty() && has_got && is_answered || from == sender && !from.is_empty()
    };
    Ok(candidates.into_iter().find(was_there).map(|(thread, _, _)| thread))
}

/// Makes `old` a part of `thread`.
fn join(db: &Connection, old: i64, thread: i64) -> Result<(), OsError> {
    let both = params![old, thread];
    run(db, "UPDATE letters SET thread = ?2 WHERE thread = ?1", both)?;
    run(db, "UPDATE known_ids SET thread = ?2 WHERE thread = ?1", both)?;
    run(db, "UPDATE joined SET thread = ?2 WHERE thread = ?1", both)?;
    run(db, "INSERT OR REPLACE INTO joined (old, thread) VALUES (?1, ?2)", both)?;
    run(
        db,
        "UPDATE threads SET
            snoozed_ms = COALESCE(snoozed_ms, (SELECT snoozed_ms FROM threads WHERE id = ?1)),
            back_ms = COALESCE(back_ms, (SELECT back_ms FROM threads WHERE id = ?1))
         WHERE id = ?2",
        both,
    )?;
    run(db, "DELETE FROM shelves WHERE thread = ?1", [old])?;
    run(db, "DELETE FROM threads WHERE id = ?1", [old]).map(|_| ())
}

/// The conversation that this one is a part of now.
pub fn current(db: &Connection, thread: i64) -> Result<i64, OsError> {
    let sql = "SELECT thread FROM joined WHERE old = ?1";
    Ok(row(db, sql, [thread], |row| row.get(0))?.unwrap_or(thread))
}

/// The subject without `Re:`, `Fwd:` and such, in small letters.
pub fn topic(subject: &str) -> String {
    let mut subject = subject.trim().to_lowercase();
    while let Some((before, rest)) = subject.split_once(':') {
        // Such as `Re[2]` and `RE (3)`.
        let word = before.trim_end_matches(|it: char| "[]() ".contains(it) || it.is_ascii_digit());
        if !ANSWERS.contains(&word) {
            break;
        }
        subject = rest.trim().to_string();
    }
    subject
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_topic_has_no_signs_of_an_answer() {
        for (subject, expected) in [
            ("Re: AW: Fwd: Lunch", "lunch"),
            ("RE[2]: Lunch: today", "lunch: today"),
            ("RV: Factura", "factura"),
            ("Note: this", "note: this"),
            ("Re:", ""),
        ] {
            assert_eq!(topic(subject), expected);
        }
    }
}
