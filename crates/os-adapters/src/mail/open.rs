//! Opens conversations, letters as their senders designed them, and files.

use std::collections::HashMap;

use os_core::mail::{Letter, LetterPart, LetterWords, MailAnswer, Person, Reminder, Reply};
use os_core::{MailFile, OsError, tr};
use rusqlite::Connection;

use super::engine::Engine;
use super::letters::original::{draw, original_page, outside_pictures};
use super::pictures;
use super::store::letters::Receivers;
use super::store::shelves::bit;
use super::store::{from_word, reminders, rows, threads, unsigned};
use super::tools::{read_file, read_letter};

impl Engine {
    /// All letters of a conversation. A text that is only on the server comes from there. Without a
    /// connection, the others are shown anyway.
    pub fn open(&self, thread: i64) -> Result<MailAnswer, OsError> {
        let (current, known) = self.store.read(|db| {
            let current = threads::current(db, thread)?;
            let mut known = letters_of(db, current)?;
            for (letter, _, _) in &mut known {
                letter.reminder = reminders::of_letter(db, letter.id)?.map(|it| Reminder {
                    at_ms: u64::try_from(it.due_ms).unwrap_or(0),
                    is_back: it.is_back,
                });
            }
            Ok((current, known))
        })?;
        if known.is_empty() {
            return Err(OsError::Invalid(tr("this conversation is not here anymore").into()));
        }
        let mut problem: Option<String> = None;
        let mut letters = Vec::new();
        for (head, is_full, reply) in known {
            let raw = match &problem {
                Some(_) if !is_full => None,
                _ => match self.raw(head.id) {
                    Ok(raw) => Some(raw),
                    Err(error) => {
                        problem = Some(error.to_string());
                        None
                    }
                },
            };
            letters.push(match raw {
                Some(raw) => whole(head, &raw, reply),
                None => without_text(head, problem.as_deref().unwrap_or_default()),
            });
        }
        let subject = letters.iter().map(|letter| &letter.subject).find(|it| !it.is_empty());
        let subject = subject.cloned().unwrap_or_default();
        letters.iter_mut().for_each(|letter| letter.thread = current);
        // Whoever asked knows the conversation by this number.
        Ok(MailAnswer::Thread { thread, subject, letters })
    }

    pub fn original(&self, letter: i64, width: u32, pictures: bool) -> Result<MailAnswer, OsError> {
        let raw = self.raw(letter)?;
        let pictures =
            if pictures { pictures::load(outside_pictures(&raw)) } else { HashMap::new() };
        let page = original_page(&raw, pictures).ok_or_else(|| {
            OsError::Invalid(tr("this letter is only text, so there is nothing more to see").into())
        })?;
        let picture = draw(self.browser.as_deref(), &page, width)?;
        Ok(MailAnswer::Original { letter, picture, links: page.links })
    }

    pub fn file(&self, letter: i64, file: usize) -> Result<MailFile, OsError> {
        read_file(&self.raw(letter)?, file)
    }
}

type Known = (Letter, bool, Option<Reply>);

/// What the database knows without the text, whether it has the text, and the answer to an invitation.
/// Letters in the trash are only shown when there is nothing else.
fn letters_of(db: &Connection, thread: i64) -> Result<Vec<Known>, OsError> {
    let found = rows(
        db,
        "SELECT id, account, from_name, from_address, receivers, subject, at_ms, unread, starred,
            is_full, reply, seen_in FROM letters WHERE thread = ?1 AND seen_in != 0
         ORDER BY at_ms, id",
        [thread],
        |row| {
            let receivers: Receivers =
                serde_json::from_str(&row.get::<_, String>(4)?).unwrap_or_default();
            let letter = Letter {
                id: row.get(0)?,
                thread,
                account: row.get(1)?,
                from: Person { name: row.get(2)?, address: row.get(3)? },
                to: receivers.to,
                cc: receivers.cc,
                subject: row.get(5)?,
                at_ms: unsigned(row, 6)?,
                unread: row.get(7)?,
                starred: row.get(8)?,
                ..Letter::default()
            };
            let reply = row.get::<_, Option<String>>(10)?.and_then(|reply| from_word(&reply));
            Ok((row.get::<_, i64>(11)?, (letter, row.get(9)?, reply)))
        },
    )?;
    let is_kept = |seen_in: i64| seen_in & bit::KEPT != 0;
    let has_kept = found.iter().any(|(seen_in, _)| is_kept(*seen_in));
    let shown = found.into_iter().filter(|(seen_in, _)| !has_kept || is_kept(*seen_in));
    Ok(shown.map(|(_, letter)| letter).collect())
}

fn whole(head: Letter, raw: &[u8], reply: Option<Reply>) -> Letter {
    let read = read_letter(raw).letter;
    let invite = read.invite.map(|mut invite| {
        invite.answered = reply.or(invite.answered);
        invite
    });
    let Letter { id, thread, account, at_ms, unread, starred, reminder, .. } = head;
    Letter { id, thread, account, at_ms, unread, starred, invite, reminder, ..read }
}

fn without_text(head: Letter, problem: &str) -> Letter {
    let words = LetterWords { text: problem.into(), ..LetterWords::default() };
    Letter { parts: vec![LetterPart::Paragraph { words: vec![words] }], ..head }
}
