//! Stores what came from the server, and tells the screens about it.

use std::collections::{BTreeSet, HashMap};

use os_core::OsError;
use os_core::mail::MailNews;
use rusqlite::{Connection, params};

use super::Visit;
use super::folder::is_told;
use crate::mail::imap::{Fetched, flag};
use crate::mail::letters::read::ReadLetter;
use crate::mail::office::Fetch;
use crate::mail::store::accounts::{self, Folder};
use crate::mail::store::letters::{self, Added, Arrived};
use crate::mail::store::{marks, row, rows, run, shelves, tasks};
use crate::mail::tools::read_letter;
use crate::mail::trouble::Trouble;

impl Visit {
    /// Keeps letters of which only the head is here yet. Returns the conversations with something that
    /// is really new for the person.
    pub(super) fn keep_heads(
        &mut self,
        folder: &Folder,
        heads: Vec<Fetched>,
        is_news: &dyn Fn(u32) -> bool,
    ) -> Result<Vec<i64>, Trouble> {
        // Somebody writes a draft in another program. It is not a letter yet.
        let heads = heads.into_iter().filter(|head| head.flags & flag::DRAFT == 0);
        let read: Vec<_> = heads.map(|head| (read_letter(&head.bytes), head)).collect();
        let now_ms = self.engine.now_ms();
        let (id, own) = (self.account.id.clone(), self.own.clone());
        let saves_sent = super::super::saves_sent(&self.account);
        let news = self.write(|db| {
            let heads = HeadsOf {
                account: &id,
                own: &own,
                folder,
                has_labels: accounts::has_labels(db, &id)?,
                saves_sent,
                now_ms,
            };
            let (mut news, mut threads) = (Vec::new(), BTreeSet::new());
            for (read, head) in &read {
                let Some(added) = keep_one_head(db, &heads, read, head)? else { continue };
                threads.insert(added.thread);
                let is_own = own.contains(&read.letter.from.address.to_lowercase());
                if is_told(folder) && added.is_new && !is_own && is_news(head.uid) {
                    if head.flags & flag::READ == 0 && !news.contains(&added.thread) {
                        news.push(added.thread);
                    }
                    // Something new in it is a reason to come back before its time.
                    marks::set_snooze(db, added.thread, None, None)?;
                }
            }
            shelves::refresh_all(db, &threads)?;
            Ok(news)
        })?;
        self.tell_changed();
        Ok(news)
    }

    /// Keeps the text of letters: `(letter, uid)`, and what the server gave for them.
    pub(super) fn keep_texts(
        &mut self,
        wanted: &[(i64, u32)],
        found: &[Fetched],
    ) -> Result<(), Trouble> {
        let by_uid: HashMap<u32, i64> =
            wanted.iter().map(|(letter, uid)| (*uid, *letter)).collect();
        let read: Vec<_> = found
            .iter()
            .filter_map(|it| Some((*by_uid.get(&it.uid)?, it, read_letter(&it.bytes))))
            .collect();
        self.write(|db| {
            read.iter()
                .try_for_each(|(letter, it, read)| letters::set_text(db, *letter, &it.bytes, read))
        })?;
        self.tell_changed();
        Ok(())
    }

    /// Letters that are not in a folder anymore.
    pub(super) fn drop_places(&mut self, folder: i64, gone: Vec<u32>) -> Result<(), Trouble> {
        if gone.is_empty() {
            return Ok(());
        }
        self.write(|db| {
            let mut threads = BTreeSet::new();
            for uid in &gone {
                threads.extend(thread_at(db, folder, *uid)?.map(|(_, thread)| thread));
                let sql = "DELETE FROM places WHERE folder = ?1 AND uid = ?2";
                run(db, sql, params![folder, uid])?;
            }
            shelves::refresh_all(db, &threads)
        })?;
        self.tell_changed();
        Ok(())
    }

    /// Flags that somebody changed in another program.
    pub(super) fn keep_flags(&mut self, folder: i64, now: &[(u32, u8)]) -> Result<(), Trouble> {
        if now.is_empty() {
            return Ok(());
        }
        self.write(|db| {
            let mut threads = BTreeSet::new();
            for (uid, flags) in now {
                let Some((letter, thread)) = thread_at(db, folder, *uid)? else { continue };
                if tasks::is_waiting(db, letter)? {
                    continue;
                }
                marks::set_flags_of_server(db, letter, folder, *uid, *flags)?;
                threads.insert(thread);
            }
            shelves::refresh_all(db, &threads)
        })?;
        self.tell_changed();
        Ok(())
    }

    /// Gets the text of a letter that somebody waits for.
    pub(super) fn fetch(&mut self, fetch: Fetch) -> Result<(), Trouble> {
        let sql = "SELECT folder, uid FROM places WHERE letter = ?1 ORDER BY uid IS NULL";
        let places = self.engine.store.read(|db| {
            rows(db, sql, [fetch.letter], |row| {
                Ok((row.get::<_, i64>(0)?, row.get::<_, Option<u32>>(1)?))
            })
        })?;
        let mut result = Ok(());
        for (folder, uid) in places {
            match self.fetch_from(fetch.letter, folder, uid) {
                Ok(true) => break,
                // It is not in this folder anymore, but maybe in the next one.
                Ok(false) | Err(Trouble::No(_)) => {}
                Err(trouble) => {
                    result = Err(trouble);
                    break;
                }
            }
        }
        // Whoever asked may not wait anymore.
        let _ = fetch.answer.send(result.clone().map_err(Trouble::into_error));
        result
    }

    /// Returns whether the letter was in this folder.
    fn fetch_from(&mut self, letter: i64, id: i64, uid: Option<u32>) -> Result<bool, Trouble> {
        let folder = self.engine.store.read(|db| accounts::folder(db, id))?;
        let Some(folder) = folder else { return Ok(false) };
        // After new numbers, this one belongs to another letter.
        let uid = if self.enter(&folder)? { None } else { uid };
        let uid = match uid {
            Some(uid) => Some(uid),
            None => self.find_letter(letter, false)?,
        };
        let Some(uid) = uid else { return Ok(false) };
        let found = self.imap.whole(&[uid])?;
        self.keep_texts(&[(letter, uid)], &found)?;
        Ok(!found.is_empty())
    }

    pub(super) fn tell_changed(&self) {
        self.engine.tell(MailNews::Changed);
        self.engine.tell(MailNews::Accounts);
    }
}

/// What every head of one folder needs to be kept.
struct HeadsOf<'a> {
    account: &'a str,
    /// The addresses of the person.
    own: &'a [String],
    folder: &'a Folder,
    has_labels: bool,
    /// The server keeps a copy of what the person sends, see `saves_sent`.
    saves_sent: bool,
    now_ms: u64,
}

/// Keeps one letter of which only the head is here yet. `None` when the person has moved it away already.
fn keep_one_head(
    db: &Connection,
    heads: &HeadsOf,
    read: &ReadLetter,
    head: &Fetched,
) -> Result<Option<Added>, OsError> {
    let (_, known) = letters::key_of(db, heads.account, read, &head.bytes)?;
    // What the person did with it counts, and the server doesn't know that yet.
    if let Some((letter, _)) = known
        && is_leaving(db, letter, heads.folder.id, heads.has_labels)?
    {
        return Ok(None);
    }
    let bit = shelves::bit_of(heads.folder.role);
    if heads.saves_sent && bit == shelves::bit::SENT {
        letters::follow_new_id(db, heads.account, heads.folder.id, read, &head.bytes)?;
    }
    let arrived = Arrived {
        account: heads.account,
        folder: heads.folder.id,
        uid: Some(head.uid),
        flags: head.flags,
        at_ms: head.at_ms,
        size: head.size,
        bytes: &head.bytes,
        is_whole: false,
    };
    let added = letters::add(db, heads.own, &arrived, read, heads.now_ms)?;
    let is_junk = bit & !shelves::bit::KEPT != 0;
    if added.is_new && !is_junk {
        letters::note_people(db, heads.account, heads.own, read, heads.now_ms)?;
    }
    Ok(Some(added))
}

/// Whether the person moved a letter out of a folder, and the server doesn't know it yet.
fn is_leaving(
    db: &Connection,
    letter: i64,
    folder: i64,
    has_labels: bool,
) -> Result<bool, OsError> {
    // A letter with labels leaves all its folders at once.
    if has_labels { tasks::is_waiting(db, letter) } else { tasks::leaves(db, letter, folder) }
}

/// The letter at a UID and its conversation.
fn thread_at(db: &Connection, folder: i64, uid: u32) -> Result<Option<(i64, i64)>, OsError> {
    let sql = "SELECT l.id, l.thread FROM places p JOIN letters l ON l.id = p.letter
         WHERE p.folder = ?1 AND p.uid = ?2";
    row(db, sql, params![folder, uid], |row| Ok((row.get(0)?, row.get(1)?)))
}
