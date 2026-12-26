//! Letters that the person writes, and those that wait to leave. They are only here, not on the server.

use os_core::mail::{Draft, DraftFile, MailPlace, MailQuery, MailRow};
use os_core::{MailFile, OsError, tr};
use rusqlite::{Connection, params};

use super::{integer, row, rows, run, unsigned};
use crate::mail::letters::write::{Outgoing, read_people};

/// The states of a draft in its table.
const DRAFT: &str = "draft";
const WAITING: &str = "waiting";
const SENDING: &str = "sending";

/// A letter that the person wrote. The others are made for them, and are not among the drafts.
pub const LETTER: &str = "letter";
pub const INVITE: &str = "invite";
pub const UNSUBSCRIBE: &str = "unsubscribe";

/// Something in the outbox.
#[derive(Debug, Clone, PartialEq)]
pub struct Parcel {
    pub id: i64,
    pub draft: Draft,
    pub kind: String,
    pub tries: u32,
    pub letter: Outgoing,
}

fn missing() -> OsError {
    OsError::Invalid(tr("this draft is not here anymore").into())
}

pub fn open(db: &Connection, id: i64) -> Result<Draft, OsError> {
    let sql = "SELECT draft FROM drafts WHERE id = ?1";
    let text = row(db, sql, [id], |row| row.get::<_, String>(0))?.ok_or_else(missing)?;
    let draft: Draft = serde_json::from_str(&text)?;
    let sql = "SELECT name, LENGTH(bytes) FROM draft_files WHERE draft = ?1 ORDER BY id";
    let files =
        rows(db, sql, [id], |row| Ok(DraftFile { name: row.get(0)?, size: unsigned(row, 1)? }))?;
    Ok(Draft { id, files, ..draft })
}

/// Keeps all but the files, which have their own way in and out. Makes a new draft for the id 0.
pub fn keep(db: &Connection, draft: &Draft, now_ms: u64) -> Result<Draft, OsError> {
    let text = serde_json::to_string(&Draft { files: Vec::new(), ..draft.clone() })?;
    let mut id = draft.id;
    if id == 0 {
        let sql = "INSERT INTO drafts (account, draft, kind, state, changed_ms)
             VALUES (?1, ?2, ?3, ?4, ?5)";
        run(db, sql, params![draft.account, text, LETTER, DRAFT, integer(now_ms)])?;
        id = db.last_insert_rowid();
    } else {
        let sql = "UPDATE drafts SET account = ?2, draft = ?3, changed_ms = ?4
             WHERE id = ?1 AND state = ?5";
        if run(db, sql, params![id, draft.account, text, integer(now_ms), DRAFT])? == 0 {
            let sql = "SELECT 1 FROM drafts WHERE id = ?1";
            return Err(if row(db, sql, [id], |_| Ok(()))?.is_some() {
                OsError::Invalid(tr("this letter is in the outbox. Take it back first").into())
            } else {
                missing()
            });
        }
    }
    open(db, id)
}

pub fn drop(db: &Connection, id: i64) -> Result<(), OsError> {
    let sql = "DELETE FROM drafts WHERE id = ?1 AND state != ?2";
    if run(db, sql, params![id, SENDING])? > 0 {
        run(db, "DELETE FROM draft_files WHERE draft = ?1", [id])?;
    }
    Ok(())
}

pub fn attach(db: &Connection, id: i64, file: &MailFile) -> Result<(), OsError> {
    let sql = "SELECT 1 FROM drafts WHERE id = ?1 AND state = ?2";
    row(db, sql, params![id, DRAFT], |_| Ok(()))?.ok_or_else(missing)?;
    let sql = "INSERT INTO draft_files (draft, name, bytes) VALUES (?1, ?2, ?3)";
    run(db, sql, params![id, file.name, file.bytes]).map(|_| ())
}

pub fn detach(db: &Connection, id: i64, file: usize) -> Result<(), OsError> {
    let sql = "DELETE FROM draft_files WHERE id =
         (SELECT id FROM draft_files WHERE draft = ?1 ORDER BY id LIMIT 1 OFFSET ?2)
         AND (SELECT state FROM drafts WHERE id = ?1) = ?3";
    run(db, sql, params![id, integer(file as u64), DRAFT]).map(|_| ())
}

pub fn files(db: &Connection, id: i64) -> Result<Vec<MailFile>, OsError> {
    let sql = "SELECT name, bytes FROM draft_files WHERE draft = ?1 ORDER BY id";
    rows(db, sql, [id], |row| Ok(MailFile { name: row.get(0)?, bytes: row.get(1)? }))
}

/// Puts a finished letter into the outbox.
pub fn queue(
    db: &Connection,
    id: i64,
    kind: &str,
    letter: &Outgoing,
    at_ms: u64,
) -> Result<(), OsError> {
    let receivers = serde_json::to_string(&(&letter.from, &letter.to))?;
    run(
        db,
        "UPDATE drafts SET kind = ?2, state = ?3, at_ms = ?4, next_ms = ?4, tries = 0,
            receivers = ?5, raw = ?6 WHERE id = ?1",
        params![id, kind, WAITING, integer(at_ms), receivers, letter.raw],
    )
    .map(|_| ())
}

/// Takes a letter out of the outbox.
pub fn take_back(db: &Connection, id: i64) -> Result<Draft, OsError> {
    let sql = "UPDATE drafts SET state = ?2, raw = NULL WHERE id = ?1 AND state = ?3 AND kind = ?4";
    if run(db, sql, params![id, DRAFT, WAITING, LETTER])? == 0 {
        return Err(OsError::Invalid(tr("this letter has left already").into()));
    }
    open(db, id)
}

/// When the next letter leaves.
pub fn next_time(db: &Connection) -> Result<Option<u64>, OsError> {
    let sql = "SELECT MIN(next_ms) FROM drafts WHERE state = ?1";
    let next = row(db, sql, [WAITING], |row| row.get::<_, Option<i64>>(0))?.flatten();
    Ok(next.and_then(|at| u64::try_from(at).ok()))
}

pub fn next_parcel(db: &Connection, now_ms: u64) -> Result<Option<Parcel>, OsError> {
    let found = row(
        db,
        "SELECT id, kind, tries, receivers, raw FROM drafts
         WHERE state = ?1 AND next_ms <= ?2 ORDER BY next_ms, id LIMIT 1",
        params![WAITING, integer(now_ms)],
        |row| {
            let raw = row.get::<_, Option<Vec<u8>>>(4)?.unwrap_or_default();
            let about = (row.get::<_, String>(1)?, row.get::<_, u32>(2)?);
            Ok((row.get::<_, i64>(0)?, about, row.get::<_, String>(3)?, raw))
        },
    )?;
    let Some((id, (kind, tries), receivers, raw)) = found else { return Ok(None) };
    let (from, to) = serde_json::from_str(&receivers)?;
    let letter = Outgoing { from, to, raw };
    Ok(Some(Parcel { id, draft: open(db, id)?, kind, tries, letter }))
}

/// The next word to the server sends it. Returns `false` when the person took it back in this moment.
pub fn set_sending(db: &Connection, id: i64) -> Result<bool, OsError> {
    let sql = "UPDATE drafts SET state = ?2 WHERE id = ?1 AND state = ?3";
    Ok(run(db, sql, params![id, SENDING, WAITING])? > 0)
}

/// Tries it again later.
pub fn postpone(db: &Connection, id: i64, until_ms: u64, problem: &str) -> Result<(), OsError> {
    let sql = "UPDATE drafts SET state = ?2, next_ms = ?3, tries = tries + 1 WHERE id = ?1
         AND state != ?4";
    run(db, sql, params![id, WAITING, integer(until_ms), DRAFT])?;
    set_problem(db, id, problem)
}

/// The account has a connection again, so there is no reason to wait.
pub fn hurry(db: &Connection, account: &str) -> Result<bool, OsError> {
    let sql = "UPDATE drafts SET next_ms = at_ms WHERE account = ?1 AND state = ?2 AND tries > 0";
    Ok(run(db, sql, [account, WAITING])? > 0)
}

/// Puts a letter back among the drafts, with the reason. What SalmOS wrote itself is gone then.
pub fn give_back(db: &Connection, id: i64, kind: &str, problem: &str) -> Result<(), OsError> {
    run(db, "UPDATE drafts SET state = ?2, raw = NULL WHERE id = ?1", params![id, DRAFT])?;
    if kind == LETTER { set_problem(db, id, problem) } else { drop(db, id) }
}

fn set_problem(db: &Connection, id: i64, problem: &str) -> Result<(), OsError> {
    let sql = "UPDATE drafts SET draft = json_set(draft, '$.problem', ?2) WHERE id = ?1";
    run(db, sql, params![id, problem]).map(|_| ())
}

/// It is sent.
pub fn finish(db: &Connection, id: i64) -> Result<(), OsError> {
    run(db, "DELETE FROM drafts WHERE id = ?1", [id])?;
    run(db, "DELETE FROM draft_files WHERE draft = ?1", [id]).map(|_| ())
}

/// Letters of which nobody knows whether they left, because SalmOS ended in that moment.
pub fn interrupted(db: &Connection) -> Result<Vec<(i64, String)>, OsError> {
    let sql = "SELECT id, kind FROM drafts WHERE state = ?1";
    rows(db, sql, [SENDING], |row| Ok((row.get(0)?, row.get(1)?)))
}

/// The rows of the lists that are made of drafts.
pub fn list(
    db: &Connection,
    query: &MailQuery,
    first: usize,
    count: usize,
) -> Result<(usize, Vec<MailRow>), OsError> {
    let is_outbox = query.place == MailPlace::Outbox;
    let order = if is_outbox { "at_ms, id" } else { "changed_ms DESC, id DESC" };
    let sql = format!(
        "SELECT d.id, d.account, d.draft, d.changed_ms, d.at_ms,
            EXISTS (SELECT 1 FROM draft_files f WHERE f.draft = d.id)
         FROM drafts d WHERE (d.state != ?1) = ?2 AND d.account = COALESCE(?3, d.account)
         ORDER BY {order}"
    );
    let found = rows(db, &sql, params![DRAFT, is_outbox, query.account], |row| {
        let draft: Draft = serde_json::from_str(&row.get::<_, String>(2)?).unwrap_or_default();
        let at_ms = unsigned(row, 3)?;
        let new = MailRow {
            thread: row.get(0)?,
            account: row.get(1)?,
            letters: 1,
            at_ms,
            has_files: row.get(5)?,
            due_ms: is_outbox.then_some(unsigned(row, 4)?),
            ..MailRow::default()
        };
        Ok((draft, new))
    })?;
    let words = query.words.to_lowercase();
    let has_words = |draft: &Draft| {
        let all = [&draft.to, &draft.cc, &draft.subject, &draft.body];
        let all = all.map(|text| text.to_lowercase()).join("\n");
        words.split_whitespace().all(|word| all.contains(word))
    };
    let found: Vec<_> = found.into_iter().filter(|(draft, _)| has_words(draft)).collect();
    let page = found.iter().skip(first).take(count).map(|(draft, row)| MailRow {
        // Half an address is no reason to hide the draft.
        people: draft.to.split(',').filter_map(|it| read_people(it).ok()).flatten().collect(),
        subject: draft.subject.clone(),
        start: draft.body.split_whitespace().take(40).collect::<Vec<_>>().join(" "),
        ..row.clone()
    });
    Ok((found.len(), page.collect()))
}
