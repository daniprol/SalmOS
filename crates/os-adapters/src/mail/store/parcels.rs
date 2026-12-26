//! The outbox: letters that are finished and leave later, or are on their way. They are in the table of the
//! drafts, because the person can take them back.

use os_core::mail::Draft;
use os_core::{OsError, tr};
use rusqlite::{Connection, params};

use super::drafts::{DRAFT, INVITE, LETTER, SENDING, WAITING, drop, in_outbox, open, set_problem};
use super::letters::set_reply;
use super::{integer, row, rows, run};
use crate::mail::letters::write::Outgoing;

/// Something in the outbox.
#[derive(Debug, Clone, PartialEq)]
pub struct Parcel {
    pub id: i64,
    pub draft: Draft,
    pub kind: String,
    pub tries: u32,
    /// Which time it is in the outbox. The person can take it back, change it and put it there again
    /// while this one is on its way to the server.
    pub turn: u32,
    pub letter: Outgoing,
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
    let queued = run(
        db,
        "UPDATE drafts SET kind = ?2, state = ?3, at_ms = ?4, next_ms = ?4, tries = 0,
            turn = turn + 1, receivers = ?5, raw = ?6 WHERE id = ?1 AND state = ?7",
        params![id, kind, WAITING, integer(at_ms), receivers, letter.raw, DRAFT],
    )?;
    if queued == 0 {
        return Err(in_outbox());
    }
    set_problem(db, id, "")
}

/// Takes a letter out of the outbox.
pub fn take_back(db: &Connection, id: i64) -> Result<Draft, OsError> {
    let sql = "UPDATE drafts SET state = ?2, raw = NULL WHERE id = ?1 AND state = ?3 AND kind = ?4";
    if run(db, sql, params![id, DRAFT, WAITING, LETTER])? == 0 {
        return Err(OsError::Invalid(tr("this letter has left already").into()));
    }
    // The person did it, so it is no letter that came back.
    set_problem(db, id, "")?;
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
        "SELECT id, kind, tries, receivers, raw, turn FROM drafts
         WHERE state = ?1 AND next_ms <= ?2 ORDER BY next_ms, id LIMIT 1",
        params![WAITING, integer(now_ms)],
        |row| {
            let raw = row.get::<_, Option<Vec<u8>>>(4)?.unwrap_or_default();
            let about = (row.get::<_, String>(1)?, row.get::<_, u32>(2)?, row.get::<_, u32>(5)?);
            Ok((row.get::<_, i64>(0)?, about, row.get::<_, String>(3)?, raw))
        },
    )?;
    let Some((id, (kind, tries, turn), receivers, raw)) = found else { return Ok(None) };
    let (from, to) = serde_json::from_str(&receivers)?;
    let letter = Outgoing { from, to, raw };
    Ok(Some(Parcel { id, draft: open(db, id)?, kind, tries, turn, letter }))
}

/// The next word to the server sends it. Returns `false` when the person took it back in the meantime,
/// also when it is in the outbox again.
pub fn set_sending(db: &Connection, id: i64, turn: u32) -> Result<bool, OsError> {
    let sql = "UPDATE drafts SET state = ?3 WHERE id = ?1 AND turn = ?2 AND state = ?4";
    Ok(run(db, sql, params![id, turn, SENDING, WAITING])? > 0)
}

/// It is still in the outbox, and for the same time.
fn is_out(db: &Connection, id: i64, turn: u32) -> Result<bool, OsError> {
    let sql = "SELECT 1 FROM drafts WHERE id = ?1 AND turn = ?2 AND state != ?3";
    Ok(row(db, sql, params![id, turn, DRAFT], |_| Ok(()))?.is_some())
}

/// Tries it again later. Nothing happens to one that the person took back.
pub fn postpone(
    db: &Connection,
    id: i64,
    turn: u32,
    until_ms: u64,
    problem: &str,
) -> Result<(), OsError> {
    if !is_out(db, id, turn)? {
        return Ok(());
    }
    let sql = "UPDATE drafts SET state = ?2, next_ms = ?3, tries = tries + 1 WHERE id = ?1";
    run(db, sql, params![id, WAITING, integer(until_ms)])?;
    set_problem(db, id, problem)
}

/// SalmOS ends before it could leave. The next start tries it at once.
pub fn leave_waiting(db: &Connection, id: i64, turn: u32) -> Result<(), OsError> {
    let sql = "UPDATE drafts SET state = ?3 WHERE id = ?1 AND turn = ?2 AND state = ?4";
    run(db, sql, params![id, turn, WAITING, SENDING]).map(|_| ())
}

/// The account has a connection again, so there is no reason to wait.
pub fn hurry(db: &Connection, account: &str) -> Result<bool, OsError> {
    let sql = "UPDATE drafts SET next_ms = at_ms WHERE account = ?1 AND state = ?2 AND tries > 0";
    Ok(run(db, sql, [account, WAITING])? > 0)
}

/// Puts a letter back among the drafts, with the reason. What SalmOS wrote itself is gone then, and an
/// invitation waits for its answer again. Returns `false` when the person took it back themselves.
pub fn give_back(db: &Connection, id: i64, turn: u32, problem: &str) -> Result<bool, OsError> {
    if !is_out(db, id, turn)? {
        return Ok(false);
    }
    run(db, "UPDATE drafts SET state = ?2, raw = NULL WHERE id = ?1", params![id, DRAFT])?;
    let sql = "SELECT kind FROM drafts WHERE id = ?1";
    let kind = row(db, sql, [id], |row| row.get::<_, String>(0))?.unwrap_or_default();
    if kind == LETTER {
        set_problem(db, id, problem)?;
        return Ok(true);
    }
    if kind == INVITE
        && let Some(letter) = open(db, id)?.answers
    {
        set_reply(db, letter, None)?;
    }
    drop(db, id)?;
    Ok(true)
}

/// It is sent.
pub fn finish(db: &Connection, id: i64, turn: u32) -> Result<(), OsError> {
    if is_out(db, id, turn)? {
        run(db, "DELETE FROM drafts WHERE id = ?1", [id])?;
        run(db, "DELETE FROM draft_files WHERE draft = ?1", [id])?;
    }
    Ok(())
}

/// Letters of which nobody knows whether they left, because SalmOS ended in that moment, each with its
/// turn.
pub fn interrupted(db: &Connection) -> Result<Vec<(i64, u32)>, OsError> {
    let sql = "SELECT id, turn FROM drafts WHERE state = ?1";
    rows(db, sql, [SENDING], |row| Ok((row.get(0)?, row.get(1)?)))
}

/// Whether something leaves until then, or is leaving right now.
pub fn has_due(db: &Connection, until_ms: u64) -> Result<bool, OsError> {
    let sql = "SELECT 1 FROM drafts WHERE state = ?1 OR state = ?2 AND next_ms <= ?3 LIMIT 1";
    Ok(row(db, sql, params![SENDING, WAITING, integer(until_ms)], |_| Ok(()))?.is_some())
}
