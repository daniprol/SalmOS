//! The rows of a list: one for each conversation.

use std::collections::HashMap;

use os_core::OsError;
use os_core::mail::{HintAction, MailHint, MailPlace, MailQuery, MailRow, Person};
use rusqlite::types::Value;
use rusqlite::{Connection, params, params_from_iter};

use super::letters::Receivers;
use super::search;
use super::shelves::{SNOOZED, bit, shelf};
use super::{drafts, from_word, integer, row, rows, unsigned};

/// A code to sign in is of no use for longer.
const CODE_LASTS_MS: u64 = 15 * 60 * 1000;
/// A letter counts as new for this long, also after somebody read it.
const NEW_MS: u64 = 24 * 60 * 60 * 1000;
/// A list shows a few names. In a long conversation, the latest ones.
const MOST_PEOPLE: usize = 12;

/// A part of a list, and how many conversations the whole one has.
pub fn list(
    db: &Connection,
    query: &MailQuery,
    first: usize,
    count: usize,
    now_ms: u64,
) -> Result<(usize, Vec<MailRow>), OsError> {
    let Some(place) = shelf(query.place) else {
        return drafts::list(db, query, first, count);
    };
    let search = search::read(&query.words);
    let (total, threads) = if search == search::Search::default() {
        shown(db, place, query.account.as_deref(), first, count)?
    } else {
        found(db, query, &search, first, count)?
    };
    let rows = threads.into_iter().map(|thread| row_of(db, thread, query.place, now_ms));
    let rows: Vec<Option<MailRow>> = rows.collect::<Result<_, _>>()?;
    Ok((total, rows.into_iter().flatten().collect()))
}

fn shown(
    db: &Connection,
    place: i64,
    account: Option<&str>,
    first: usize,
    count: usize,
) -> Result<(usize, Vec<i64>), OsError> {
    let filter = if account.is_some() { "AND account = ?2" } else { "AND ?2 IS NULL" };
    let sql = format!("SELECT COUNT(*) FROM shelves WHERE place = ?1 {filter}");
    let total = row(db, &sql, params![place, account], |row| unsigned(row, 0))?.unwrap_or(0);
    // What comes back first is on top.
    let order = if place == SNOOZED { "at_ms, thread" } else { "at_ms DESC, thread DESC" };
    let sql = format!(
        "SELECT thread FROM shelves WHERE place = ?1 {filter} ORDER BY {order} LIMIT ?3 OFFSET ?4"
    );
    let page = params![place, account, integer(count as u64), integer(first as u64)];
    Ok((total as usize, rows(db, &sql, page, |row| row.get(0))?))
}

/// Conversations with a letter that has all that somebody searches for, the latest such letter first.
fn found(
    db: &Connection,
    query: &MailQuery,
    search: &search::Search,
    first: usize,
    count: usize,
) -> Result<(usize, Vec<i64>), OsError> {
    let mut values: Vec<Value> = Vec::new();
    let mut sql = "SELECT l.thread, l.at_ms FROM ".to_string();
    if search.matches.is_empty() {
        sql += "letters l WHERE 1";
    } else {
        sql += "words CROSS JOIN letters l ON l.id = words.rowid WHERE words MATCH ?";
        values.push(Value::Text(search.matches.clone()));
    }
    let wanted = match query.place {
        MailPlace::Spam => bit::SPAM,
        MailPlace::Trash => bit::TRASH,
        _ if search.names_folder => -1,
        _ => bit::KEPT,
    };
    sql += &format!(" AND l.seen_in & {wanted} != 0");
    if let Some(account) = &query.account {
        sql += " AND l.account = ?";
        values.push(Value::Text(account.clone()));
    }
    for (condition, with) in &search.conditions {
        sql += &format!(" AND {condition}");
        values.extend(with.iter().cloned());
    }
    let mut latest: HashMap<i64, i64> = HashMap::new();
    rows(db, &sql, params_from_iter(values), |row| {
        let (thread, at_ms) = (row.get(0)?, row.get(1)?);
        let known = latest.entry(thread).or_insert(at_ms);
        *known = at_ms.max(*known);
        Ok(())
    })?;
    let mut found: Vec<(i64, i64)> =
        latest.into_iter().map(|(thread, at_ms)| (at_ms, thread)).collect();
    found.sort_unstable_by(|one, other| other.cmp(one));
    let page = found.iter().skip(first).take(count).map(|(_, thread)| *thread).collect();
    Ok((found.len(), page))
}

struct Line {
    id: i64,
    at_ms: u64,
    from: Person,
    receivers: String,
    subject: String,
    start: String,
    unread: bool,
    starred: bool,
    answered: bool,
    has_files: bool,
    is_own: bool,
    hint: Option<String>,
    reply: Option<String>,
    seen_in: i64,
}

/// A conversation as a list shows it. `None` when it has no letters there anymore.
pub fn row_of(
    db: &Connection,
    thread: i64,
    place: MailPlace,
    now_ms: u64,
) -> Result<Option<MailRow>, OsError> {
    let mut lines = rows(
        db,
        "SELECT id, at_ms, from_name, from_address, receivers, subject, start, unread, starred,
            answered, has_files, is_own, hint, reply, seen_in
         FROM letters WHERE thread = ?1 ORDER BY at_ms, id",
        [thread],
        |row| {
            Ok(Line {
                id: row.get(0)?,
                at_ms: unsigned(row, 1)?,
                from: Person { name: row.get(2)?, address: row.get(3)? },
                receivers: row.get(4)?,
                subject: row.get(5)?,
                start: row.get(6)?,
                unread: row.get(7)?,
                starred: row.get(8)?,
                answered: row.get(9)?,
                has_files: row.get(10)?,
                is_own: row.get(11)?,
                hint: row.get(12)?,
                reply: row.get(13)?,
                seen_in: row.get(14)?,
            })
        },
    )?;
    let wanted = match place {
        MailPlace::Spam => bit::SPAM,
        MailPlace::Trash => bit::TRASH,
        _ => bit::KEPT,
    };
    // A search with `in:trash` finds letters that nothing else shows.
    if lines.iter().any(|line| line.seen_in & wanted != 0) {
        lines.retain(|line| line.seen_in & wanted != 0);
    } else {
        lines.retain(|line| line.seen_in != 0);
    }
    let about = row(
        db,
        "SELECT account, snoozed_ms, back_ms, suggested, suggested_for FROM threads WHERE id = ?1",
        [thread],
        |row| {
            let suggested = row.get::<_, Option<String>>(3)?.unwrap_or_default();
            let times = (row.get::<_, Option<i64>>(1)?, row.get::<_, Option<i64>>(2)?);
            Ok((row.get::<_, String>(0)?, times, suggested, row.get::<_, Option<i64>>(4)?))
        },
    )?;
    let (Some(last), Some((account, (snoozed_ms, back_ms), suggested, suggested_for))) =
        (lines.last(), about)
    else {
        return Ok(None);
    };
    let is_sent = place == MailPlace::Sent;
    let shown = if is_sent { lines.iter().rev().find(|line| line.is_own) } else { None };
    let shown = shown.unwrap_or(last);
    let received = lines.iter().rev().find(|line| !line.is_own);
    let back_ms = back_ms.and_then(|at| u64::try_from(at).ok()).unwrap_or(0);
    let suggested = suggested_for.filter(|letter| *letter == last.id).map(|_| suggested);
    Ok(Some(MailRow {
        problem: String::new(),
        thread,
        account,
        people: if is_sent { receivers(shown) } else { writers(&lines) },
        letters: lines.len(),
        subject: lines
            .iter()
            .map(|line| &line.subject)
            .find(|it| !it.is_empty())
            .cloned()
            .unwrap_or_default(),
        start: shown.start.clone(),
        at_ms: if place == MailPlace::Inbox { shown.at_ms.max(back_ms) } else { shown.at_ms },
        unread: lines.iter().any(|line| line.unread),
        starred: lines.iter().any(|line| line.starred),
        answered: received.is_some_and(|line| line.answered),
        has_files: lines.iter().any(|line| line.has_files),
        due_ms: snoozed_ms.and_then(|at| u64::try_from(at).ok()),
        hint: hint(last, suggested.as_deref(), now_ms),
    }))
}

/// What the fixed rules saw in a new letter, or what the small model suggested for it.
fn hint(last: &Line, suggested: Option<&str>, now_ms: u64) -> Option<MailHint> {
    let age = now_ms.saturating_sub(last.at_ms);
    let fixed = last.hint.as_ref().filter(|_| last.unread || age < NEW_MS);
    let fixed = fixed.and_then(|hint| serde_json::from_str::<MailHint>(hint).ok());
    let fixed = fixed.filter(|hint| match hint {
        MailHint::Code { .. } => age < CODE_LASTS_MS,
        MailHint::Invite { .. } => last.reply.is_none(),
        _ => true,
    });
    fixed.or_else(|| {
        let action = from_word::<HintAction>(suggested?)?;
        Some(MailHint::Suggested { action })
    })
}

/// Who wrote in it, each once, at the place of their latest letter.
fn writers(lines: &[Line]) -> Vec<Person> {
    let mut people: Vec<Person> = Vec::new();
    for line in lines.iter().rev() {
        let is_known = |known: &Person| known.address.eq_ignore_ascii_case(&line.from.address);
        if people.len() < MOST_PEOPLE && !people.iter().any(is_known) {
            people.push(line.from.clone());
        }
    }
    people.reverse();
    people
}

fn receivers(line: &Line) -> Vec<Person> {
    let all: Receivers = serde_json::from_str(&line.receivers).unwrap_or_default();
    all.to.into_iter().chain(all.cc).take(MOST_PEOPLE).collect()
}
