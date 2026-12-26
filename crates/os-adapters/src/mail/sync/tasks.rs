//! Does on the server what the person did here, in the same order.

use os_core::OsError;
use os_core::mail::MailNews;
use rusqlite::{Connection, params};

use super::Visit;
use crate::mail::store::tasks::{self, Kind, Task};
use crate::mail::store::{accounts, raws, row, run};
use crate::mail::trouble::Trouble;

/// What a letter is on the server, before it can be changed there.
struct About {
    key: String,
    at_ms: u64,
}

impl Visit {
    pub(super) fn do_tasks(&mut self) -> Result<(), Trouble> {
        let id = self.account.id.clone();
        loop {
            // A look that changes nothing is much cheaper.
            let sql = "SELECT 1 FROM tasks WHERE account = ?1 LIMIT 1";
            let has_some = self.engine.store.read(|db| row(db, sql, [&id], |_| Ok(())))?;
            if has_some.is_none() {
                return Ok(());
            }
            let batch = self.write(|db| tasks::begin(db, &id))?;
            let Some(first) = batch.first() else { return Ok(()) };
            match self.carry_out(first, &batch) {
                Ok(uids) => self.write(|db| {
                    batch.iter().try_for_each(|task| {
                        let new = task.uid.and_then(|uid| uids.iter().find(|(old, _)| *old == uid));
                        let new = new.or(uids.first().filter(|_| task.uid.is_none()));
                        tasks::done(db, task, new.map(|(_, new)| *new))
                    })
                })?,
                Err(Trouble::No(_)) if first.tries == 0 => {
                    self.write(|db| batch.iter().try_for_each(|task| tasks::failed(db, task)))?;
                    // The folder may be missing.
                    self.make_target(first)?;
                }
                // The server doesn't want it, so the truth is what the server has.
                Err(Trouble::No(_)) => {
                    self.write(|db| batch.iter().try_for_each(|task| give_up(db, task)))?;
                    self.office.wish(|wishes| wishes.all = true);
                    self.engine.tell(MailNews::Changed);
                }
                Err(trouble) => return Err(trouble),
            }
        }
    }

    /// Returns the old and the new UIDs of letters that are somewhere else now.
    fn carry_out(&mut self, first: &Task, batch: &[Task]) -> Result<Vec<(u32, u32)>, Trouble> {
        self.make_folders()?;
        let folders = self.engine.store.read(|db| {
            let target = first.target.map(|id| accounts::folder(db, id)).transpose()?.flatten();
            Ok((accounts::folder(db, first.folder)?, target))
        })?;
        // A folder that is gone took its letters with it.
        let (Some(folder), target) = folders else { return Ok(Vec::new()) };
        if first.kind == Kind::Append {
            return self.append(first, &folder.path);
        }
        self.imap.enter(&folder.path)?;
        let mut uids: Vec<u32> = batch.iter().filter_map(|task| task.uid).collect();
        if uids.is_empty() {
            uids = self.find_letter(first.letter)?;
        }
        if uids.is_empty() {
            return Ok(Vec::new());
        }
        match first.kind {
            Kind::Mark | Kind::Unmark => {
                match self.imap.mark(&uids, &first.flags, first.kind == Kind::Mark) {
                    // Not every server lets one have words of one's own.
                    Err(Trouble::No(_)) if first.flags.starts_with('$') => Ok(Vec::new()),
                    result => result.map(|()| Vec::new()),
                }
            }
            Kind::Delete => self.imap.delete(&uids).map(|()| Vec::new()),
            Kind::Move | Kind::Copy => {
                let Some(target) = target else { return Ok(Vec::new()) };
                if first.kind == Kind::Move {
                    self.imap.move_to(&uids, &target.path)
                } else {
                    self.imap.copy_to(&uids, &target.path)
                }
            }
            Kind::Append => Ok(Vec::new()),
        }
    }

    /// Finds a letter whose UID nobody has told yet, in the open folder.
    fn find_letter(&mut self, letter: i64) -> Result<Vec<u32>, Trouble> {
        match self.engine.store.read(|db| about(db, letter))? {
            Some(about) if !about.key.starts_with("hash:") => self.imap.find(&about.key),
            _ => Ok(Vec::new()),
        }
    }

    /// Puts a letter that was sent into its folder, unless the server did that itself.
    fn append(&mut self, task: &Task, path: &str) -> Result<Vec<(u32, u32)>, Trouble> {
        self.imap.enter(path)?;
        if let Some(uid) = self.find_letter(task.letter)?.first() {
            return Ok(vec![(0, *uid)]);
        }
        let (raw, about) = self
            .engine
            .store
            .read(|db| Ok((raws::get(db, task.letter)?, about(db, task.letter)?)))?;
        let (Some(raw), Some(about)) = (raw, about) else { return Ok(Vec::new()) };
        let uid = self.imap.append(path, "\\Seen", about.at_ms, &raw)?;
        Ok(uid.map(|uid| (0, uid)).into_iter().collect())
    }

    fn make_target(&mut self, task: &Task) -> Result<(), Trouble> {
        let Some(target) = task.target else { return Ok(()) };
        let folder = self.engine.store.read(|db| accounts::folder(db, target))?;
        let Some(folder) = folder else { return Ok(()) };
        match self.imap.create(&folder.path) {
            Ok(()) | Err(Trouble::No(_)) => Ok(()),
            Err(trouble) => Err(trouble),
        }
    }
}

fn about(db: &Connection, letter: i64) -> Result<Option<About>, OsError> {
    row(db, "SELECT key, at_ms FROM letters WHERE id = ?1", [letter], |row| {
        Ok(About { key: row.get(0)?, at_ms: crate::mail::store::unsigned(row, 1)? })
    })
}

/// Forgets a task that the server refuses. The next look at its folders shows what is true.
fn give_up(db: &Connection, task: &Task) -> Result<(), OsError> {
    tasks::drop(db, task.id)?;
    // A letter that was sent stays here, even if the server has no room for it.
    let since = if task.kind == Kind::Append { i64::MAX } else { 0 };
    let sql = "UPDATE places SET since_ms = ?2 WHERE letter = ?1 AND uid IS NULL";
    run(db, sql, params![task.letter, since])?;
    let sql = "UPDATE folders SET status = '', changes = 0, next = 0 WHERE id = ?1 OR id = ?2";
    run(db, sql, params![task.folder, task.target]).map(|_| ())
}
