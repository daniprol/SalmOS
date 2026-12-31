//! The rows of a list: one for each conversation.

use std::collections::HashMap;

use os_core::OsError;
use os_core::mail::{HintAction, MailHint, MailPlace, MailQuery, MailRow, Person};
use rusqlite::types::Value;
use rusqlite::{Connection, params, params_from_iter};

use super::letters::Receivers;
use super::reminders::{self, Reminder};
use super::search;
use super::shelves::{SNOOZED, bit, shelf};
use super::threads::ThreadInfo;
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

/// One letter of a conversation, as much as a list needs of it.
struct LetterRow {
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
    let letters = shown_letters(read_letters(db, thread)?, place);
    let Some(info) = ThreadInfo::read(db, thread)? else {
        return Ok(None);
    };
    if letters.is_empty() {
        return Ok(None);
    }
    let mut row = make_row(thread, place, &letters, info, now_ms);
    if let Some(reminder) = reminders::of_thread(db, thread)?.into_iter().next() {
        remind(&mut row, reminder, place, &letters);
    }
    Ok(Some(row))
}

/// All the letters of a conversation, the oldest first.
fn read_letters(db: &Connection, thread: i64) -> Result<Vec<LetterRow>, OsError> {
    rows(
        db,
        "SELECT id, at_ms, from_name, from_address, receivers, subject, start, unread, starred,
            answered, has_files, is_own, hint, reply, seen_in
         FROM letters WHERE thread = ?1 ORDER BY at_ms, id",
        [thread],
        |row| {
            Ok(LetterRow {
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
    )
}

/// The letters that the list of `place` shows.
fn shown_letters(mut letters: Vec<LetterRow>, place: MailPlace) -> Vec<LetterRow> {
    let wanted = match place {
        MailPlace::Spam => bit::SPAM,
        MailPlace::Trash => bit::TRASH,
        _ => bit::KEPT,
    };
    // A search with `in:trash` finds letters that nothing else shows.
    if letters.iter().any(|letter| letter.seen_in & wanted != 0) {
        letters.retain(|letter| letter.seen_in & wanted != 0);
    } else {
        letters.retain(|letter| letter.seen_in != 0);
    }
    letters
}

/// The row of a conversation with at least one letter.
fn make_row(
    thread: i64,
    place: MailPlace,
    letters: &[LetterRow],
    info: ThreadInfo,
    now_ms: u64,
) -> MailRow {
    let last = &letters[letters.len() - 1];
    let is_sent = place == MailPlace::Sent;
    // In the list of sent letters, the latest letter of the person; elsewhere the latest one.
    let mut shown = last;
    if is_sent && let Some(own) = letters.iter().rev().find(|letter| letter.is_own) {
        shown = own;
    }
    let received = letters.iter().rev().find(|letter| !letter.is_own);
    let back_ms = info.back_ms.and_then(|at| u64::try_from(at).ok()).unwrap_or(0);
    // A suggestion counts only while the letter that it was for is still the latest.
    let suggested = if info.suggested_for == Some(last.id) { Some(info.suggested) } else { None };
    let subject = letters.iter().map(|letter| &letter.subject).find(|it| !it.is_empty());
    MailRow {
        problem: String::new(),
        thread,
        account: info.account,
        people: if is_sent { receivers(shown) } else { writers(letters) },
        letters: letters.len(),
        subject: subject.cloned().unwrap_or_default(),
        start: shown.start.clone(),
        at_ms: if place == MailPlace::Inbox { shown.at_ms.max(back_ms) } else { shown.at_ms },
        unread: letters.iter().any(|letter| letter.unread),
        starred: letters.iter().any(|letter| letter.starred),
        answered: received.is_some_and(|letter| letter.answered),
        has_files: letters.iter().any(|letter| letter.has_files),
        due_ms: info.snoozed_ms.and_then(|at| u64::try_from(at).ok()),
        hint: hint(last, suggested.as_deref(), now_ms),
    }
}

/// What is different in the row of a conversation with a letter that waits for an answer.
fn remind(row: &mut MailRow, reminder: Reminder, place: MailPlace, letters: &[LetterRow]) {
    let due_ms = u64::try_from(reminder.due_ms).unwrap_or(0);
    if reminder.is_back {
        row.hint = Some(MailHint::Remind { letter: reminder.letter });
        if place == MailPlace::Inbox {
            row.at_ms = row.at_ms.max(due_ms);
        }
    } else if place == MailPlace::Snoozed {
        row.due_ms = Some(row.due_ms.map_or(due_ms, |at| at.min(due_ms)));
    }
    // Nobody else has written there yet, so it says who should.
    let letter = letters.iter().find(|letter| letter.id == reminder.letter);
    if letters.iter().all(|letter| letter.is_own)
        && let Some(letter) = letter
    {
        row.people = receivers(letter);
    }
}

/// What the fixed rules saw in a new letter, or what the small model suggested for it.
fn hint(last: &LetterRow, suggested: Option<&str>, now_ms: u64) -> Option<MailHint> {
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
fn writers(letters: &[LetterRow]) -> Vec<Person> {
    let mut people: Vec<Person> = Vec::new();
    for letter in letters.iter().rev() {
        let is_known = |known: &Person| known.address.eq_ignore_ascii_case(&letter.from.address);
        if people.len() < MOST_PEOPLE && !people.iter().any(is_known) {
            people.push(letter.from.clone());
        }
    }
    people.reverse();
    people
}

fn receivers(letter: &LetterRow) -> Vec<Person> {
    let all: Receivers = serde_json::from_str(&letter.receivers).unwrap_or_default();
    all.to.into_iter().chain(all.cc).take(MOST_PEOPLE).collect()
}
