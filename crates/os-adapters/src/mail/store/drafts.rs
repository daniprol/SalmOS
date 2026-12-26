//! Letters that the person writes. They are only here, not on the server. [`super::parcels`] has what
//! happens to them in the outbox.

use os_core::mail::{Draft, DraftFile, MailPlace, MailQuery, MailRow};
use os_core::{MailFile, OsError, tr};
use rusqlite::{Connection, params};

use super::{integer, row, rows, run, unsigned};
use crate::mail::letters::write::read_people;

/// The states of a draft in its table. It is in the outbox while it is waiting or sending.
pub const DRAFT: &str = "draft";
pub const WAITING: &str = "waiting";
pub const SENDING: &str = "sending";

/// A letter that the person wrote. The others are made for them, and are not among the drafts.
pub const LETTER: &str = "letter";
pub const INVITE: &str = "invite";
pub const UNSUBSCRIBE: &str = "unsubscribe";

fn missing() -> OsError {
    OsError::Invalid(tr("this draft is not here anymore").into())
}

pub fn in_outbox() -> OsError {
    OsError::Invalid(tr("this letter is in the outbox. Take it back first").into())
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

/// Keeps all but the files, which have their own way in and out. Makes a new draft for the id 0. Why it
/// could not be sent stays with it until somebody changes something.
pub fn keep(db: &Connection, draft: &Draft, now_ms: u64) -> Result<Draft, OsError> {
    let mut id = draft.id;
    let before = if id == 0 { Draft::default() } else { open(db, id)? };
    let words = |it: &Draft| {
        [&it.account, &it.to, &it.cc, &it.bcc, &it.subject, &it.body].map(String::clone)
    };
    let is_same = words(&before) == words(draft) && before.with_original == draft.with_original;
    let problem = if is_same { before.problem } else { String::new() };
    let text = serde_json::to_string(&Draft { files: Vec::new(), problem, ..draft.clone() })?;
    if id == 0 {
        let sql = "INSERT INTO drafts (account, draft, kind, state, changed_ms)
             VALUES (?1, ?2, ?3, ?4, ?5)";
        run(db, sql, params![draft.account, text, LETTER, DRAFT, integer(now_ms)])?;
        id = db.last_insert_rowid();
    } else {
        let sql = "UPDATE drafts SET account = ?2, draft = ?3, changed_ms = ?4
             WHERE id = ?1 AND state = ?5";
        if run(db, sql, params![id, draft.account, text, integer(now_ms), DRAFT])? == 0 {
            return Err(in_outbox());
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
    run(db, sql, params![id, file.name, file.bytes])?;
    set_problem(db, id, "")
}

pub fn detach(db: &Connection, id: i64, file: usize) -> Result<(), OsError> {
    let sql = "DELETE FROM draft_files WHERE id =
         (SELECT id FROM draft_files WHERE draft = ?1 ORDER BY id LIMIT 1 OFFSET ?2)
         AND (SELECT state FROM drafts WHERE id = ?1) = ?3";
    if run(db, sql, params![id, integer(file as u64), DRAFT])? > 0 {
        set_problem(db, id, "")?;
    }
    Ok(())
}

pub fn files(db: &Connection, id: i64) -> Result<Vec<MailFile>, OsError> {
    let sql = "SELECT name, bytes FROM draft_files WHERE draft = ?1 ORDER BY id";
    rows(db, sql, [id], |row| Ok(MailFile { name: row.get(0)?, bytes: row.get(1)? }))
}

pub fn set_problem(db: &Connection, id: i64, problem: &str) -> Result<(), OsError> {
    let sql = "UPDATE drafts SET draft = json_set(draft, '$.problem', ?2) WHERE id = ?1";
    run(db, sql, params![id, problem]).map(|_| ())
}

/// How many drafts are there because they could not be sent.
pub fn count_not_sent(db: &Connection) -> Result<usize, OsError> {
    let sql = "SELECT COUNT(*) FROM drafts WHERE state = ?1
         AND COALESCE(json_extract(draft, '$.problem'), '') != ''";
    Ok(row(db, sql, [DRAFT], |row| unsigned(row, 0))?.unwrap_or(0) as usize)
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
        problem: draft.problem.clone(),
        start: draft.body.split_whitespace().take(40).collect::<Vec<_>>().join(" "),
        ..row.clone()
    });
    Ok((found.len(), page.collect()))
}
