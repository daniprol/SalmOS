//! Finds out what is new, gone or changed in a folder. Everything is compared with the numbers of the
//! server, so that it doesn't matter where the last try ended.

use std::collections::{HashMap, HashSet};

use os_core::OsError;
use os_core::mail::{FolderRole, MailNews, MailPlace};
use rusqlite::{Connection, params};

use super::Visit;
use crate::mail::imap::flag;
use crate::mail::store::accounts::{self, Folder};
use crate::mail::store::{integer, lists, rows, run, unsigned};
use crate::mail::trouble::Trouble;

/// The first letters come in a small step, so that there is something to see at once.
const FIRST_STEP: usize = 25;
const STEP: usize = 200;
/// Whole letters that are loaded together, by their number and their size.
const MOST_TEXTS: usize = 40;
const MOST_TEXT_BYTES: u64 = 2 * 1024 * 1024;
/// Larger letters stay on the server until somebody opens them.
const LARGE: u64 = 5 * 1024 * 1024;
/// Without CONDSTORE, only the flags of the latest letters are looked at each time.
const LATEST: usize = 500;
/// How long a letter may be in a folder without a UID from the server.
const LOST_MS: u64 = 60 * 60 * 1000;
const DAY_MS: u64 = 24 * 60 * 60 * 1000;
/// The news about new letters have at most so many of them. The agent may wait for any, so a night without SalmOS fits in.
const MOST_ROWS: usize = 200;

impl Visit {
    /// Looks into a folder only if its numbers are not the same as last time.
    pub(super) fn sync_if_changed(&mut self, folder: &Folder) -> Result<(), Trouble> {
        let (status, _) = self.imap.status(&folder.path)?;
        if folder.is_loaded && !status.is_empty() && status == folder.status {
            return Ok(());
        }
        self.sync(folder)?;
        let sql = "UPDATE folders SET status = ?2 WHERE id = ?1";
        self.write(|db| run(db, sql, params![folder.id, status])).map(|_| ())
    }

    pub(super) fn sync(&mut self, folder: &Folder) -> Result<(), Trouble> {
        let now = self.imap.select(&folder.path)?;
        let is_same_numbering = folder.validity == now.validity;
        self.write(|db| accounts::note_validity(db, folder.id, now.validity))?;
        let known = self.engine.store.read(|db| known_uids(db, folder.id))?;
        let mut new = Vec::new();
        let is_as_before = is_same_numbering && now.next != 0 && folder.next == now.next;
        if !(folder.is_loaded && is_as_before && known.len() == now.count) {
            let there = self.imap.uids()?;
            new = there.iter().copied().filter(|uid| !known.contains_key(uid)).collect();
            let there: HashSet<u32> = there.into_iter().collect();
            let gone = known.keys().copied().filter(|uid| !there.contains(uid)).collect();
            self.drop_places(folder.id, gone)?;
        }
        if is_same_numbering {
            self.sync_flags(folder, now.changes, &known)?;
        }
        // The latest first.
        new.reverse();
        let mut arrived = Vec::new();
        let mut left = new.as_slice();
        while !left.is_empty() {
            let step = if left.len() == new.len() { FIRST_STEP } else { STEP };
            let (batch, rest) = left.split_at(step.min(left.len()));
            left = rest;
            self.do_urgent()?;
            if self.imap.enter(&folder.path)? != now.validity {
                // The next look begins anew.
                return Ok(());
            }
            let heads = self.imap.heads(batch)?;
            // Without a number from the last time, nobody knows what came since then.
            let knows_next = folder.is_loaded && is_same_numbering && folder.next != 0;
            let is_news = |uid: u32| knows_next && uid >= folder.next;
            arrived.extend(self.keep_heads(folder, heads, &is_news)?);
            self.show_progress_of(folder)?;
        }
        self.load_texts(folder)?;
        self.tell_new(&arrived)?;
        let (next, changes) = (now.next, integer(now.changes));
        let lost = integer(self.engine.now_ms().saturating_sub(LOST_MS));
        let sql = "UPDATE folders SET next = ?2, changes = ?3, is_loaded = 1
             WHERE id = ?1 AND validity = ?4";
        let has_lost = self.write(|db| {
            run(db, sql, params![folder.id, next, changes, now.validity])?;
            drop_unconfirmed(db, folder.id, lost)
        })?;
        if has_lost {
            self.tell_changed();
        }
        Ok(())
    }

    fn show_progress_of(&mut self, folder: &Folder) -> Result<(), Trouble> {
        if folder.is_loaded { Ok(()) } else { self.show_progress() }
    }

    fn sync_flags(
        &mut self,
        folder: &Folder,
        changes: u64,
        known: &HashMap<u32, u8>,
    ) -> Result<(), Trouble> {
        if known.is_empty() || changes != 0 && folder.changes == changes {
            return Ok(());
        }
        let found = if changes != 0 && folder.changes != 0 {
            self.imap.flags(1, Some(folder.changes))?
        } else {
            let mut uids: Vec<u32> = known.keys().copied().collect();
            uids.sort_unstable();
            self.imap.flags(uids[uids.len().saturating_sub(LATEST)], None)?
        };
        let is_changed = |(uid, flags): &(u32, u8)| known.get(uid).is_some_and(|it| it != flags);
        let (gone, changed): (Vec<_>, Vec<_>) =
            found.into_iter().filter(is_changed).partition(|(_, flags)| flags & flag::DELETED != 0);
        // Another program marked them, and nobody shows them anymore.
        self.drop_places(folder.id, gone.into_iter().map(|(uid, _)| uid).collect())?;
        self.keep_flags(folder.id, &changed)
    }

    /// Loads whole letters, the latest first, as far back as the person wants.
    fn load_texts(&mut self, folder: &Folder) -> Result<(), Trouble> {
        let since = match self.account.days {
            0 => 0,
            days => self.engine.now_ms().saturating_sub(u64::from(days) * DAY_MS),
        };
        let mut tried = HashSet::new();
        loop {
            let mut wanted = self
                .engine
                .store
                .read(|db| without_text(db, &self.account.id, folder.id, since))?;
            wanted.retain(|(letter, _, _)| !tried.contains(letter));
            let mut size = 0;
            let batch: Vec<(i64, u32)> = wanted
                .into_iter()
                .take_while(|(_, _, bytes)| {
                    size += bytes;
                    size <= MOST_TEXT_BYTES.max(*bytes)
                })
                .take(MOST_TEXTS)
                .map(|(letter, uid, _)| (letter, uid))
                .collect();
            if batch.is_empty() {
                return Ok(());
            }
            self.do_urgent()?;
            if self.enter(folder)? {
                return Ok(());
            }
            let uids: Vec<u32> = batch.iter().map(|(_, uid)| *uid).collect();
            let letters = self.imap.whole(&uids)?;
            self.keep_texts(&batch, &letters)?;
            tried.extend(batch.into_iter().map(|(letter, _)| letter));
        }
    }

    /// Tells of letters that came while the account was here already.
    fn tell_new(&self, threads: &[i64]) -> Result<(), Trouble> {
        if threads.is_empty() {
            return Ok(());
        }
        let now_ms = self.engine.now_ms();
        let rows = self.engine.store.read(|db| {
            let shown = threads.iter().take(MOST_ROWS);
            let rows = shown.map(|thread| lists::row_of(db, *thread, MailPlace::Inbox, now_ms));
            Ok(rows.collect::<Result<Vec<_>, _>>()?.into_iter().flatten().collect())
        })?;
        self.engine.tell(MailNews::New { count: threads.len(), rows });
        Ok(())
    }
}

/// Whether letters that come into this folder are worth to be told.
pub fn is_told(folder: &Folder) -> bool {
    folder.role == Some(FolderRole::Inbox)
}

fn known_uids(db: &Connection, folder: i64) -> Result<HashMap<u32, u8>, OsError> {
    let sql = "SELECT uid, flags FROM places WHERE folder = ?1 AND uid IS NOT NULL";
    Ok(rows(db, sql, [folder], |row| Ok((row.get(0)?, row.get(1)?)))?.into_iter().collect())
}

/// The server never told where these letters are, so they are not there. Returns whether there were any.
fn drop_unconfirmed(db: &Connection, folder: i64, before_ms: i64) -> Result<bool, OsError> {
    let filter = "folder = ?1 AND uid IS NULL AND since_ms < ?2
         AND NOT EXISTS (SELECT 1 FROM tasks t WHERE t.letter = places.letter)";
    let sql = format!(
        "SELECT DISTINCT l.thread FROM letters l JOIN places ON places.letter = l.id WHERE {filter}"
    );
    let threads = rows(db, &sql, [folder, before_ms], |row| row.get::<_, i64>(0))?;
    if threads.is_empty() {
        return Ok(false);
    }
    run(db, &format!("DELETE FROM places WHERE {filter}"), [folder, before_ms])?;
    crate::mail::store::shelves::refresh_all(db, &threads.into_iter().collect())?;
    Ok(true)
}

/// Letters without their text: `(letter, uid, size)`.
fn without_text(
    db: &Connection,
    account: &str,
    folder: i64,
    since_ms: u64,
) -> Result<Vec<(i64, u32, u64)>, OsError> {
    rows(
        db,
        "SELECT l.id, p.uid, l.size FROM letters l INDEXED BY letters_without_text
         JOIN places p ON p.letter = l.id
         WHERE l.account = ?1 AND l.is_full = 0 AND l.at_ms >= ?3 AND l.size <= ?4
            AND p.folder = ?2 AND p.uid IS NOT NULL
         ORDER BY l.at_ms DESC LIMIT 400",
        params![account, folder, integer(since_ms), integer(LARGE)],
        |row| Ok((row.get(0)?, row.get(1)?, unsigned(row, 2)?)),
    )
}
