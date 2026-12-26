//! Does on the server what the person did here, in the same order.

use os_core::OsError;
use os_core::mail::MailNews;
use rusqlite::{Connection, params};

use super::Visit;
use crate::mail::imap::Moved;
use crate::mail::store::accounts::{self, Folder};
use crate::mail::store::letters::{identity, mark_of};
use crate::mail::store::tasks::{self, Kind, Task};
use crate::mail::store::{raws, row, run};
use crate::mail::tools::read_letter;
use crate::mail::trouble::Trouble;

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
                Ok(Some(moved)) => self.write(|db| {
                    if let Some(folder) = first.place_after().filter(|_| !moved.uids.is_empty()) {
                        accounts::note_validity(db, folder, moved.validity)?;
                    }
                    batch.iter().try_for_each(|task| {
                        let uids = &moved.uids;
                        let new = task.uid.and_then(|uid| uids.iter().find(|(old, _)| *old == uid));
                        let new = new.or(uids.first().filter(|_| task.uid.is_none()));
                        tasks::done(db, task, new.map(|(_, new)| *new))
                    })
                })?,
                // The tasks know their letters by old numbers, and are not the same anymore.
                Ok(None) => {}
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

    /// Returns where the letters are now, or `None` when the server has numbered their folder anew.
    fn carry_out(&mut self, first: &Task, batch: &[Task]) -> Result<Option<Moved>, Trouble> {
        self.make_folders()?;
        let folders = self.engine.store.read(|db| {
            let target = first.target.map(|id| accounts::folder(db, id)).transpose()?.flatten();
            Ok((accounts::folder(db, first.folder)?, target))
        })?;
        // A folder that is gone took its letters with it.
        let (Some(folder), target) = folders else { return Ok(Some(Moved::default())) };
        if self.enter(&folder)? {
            return Ok(None);
        }
        if first.kind == Kind::Append {
            return self.append(first, &folder).map(Some);
        }
        let mut uids: Vec<u32> = batch.iter().filter_map(|task| task.uid).collect();
        if uids.is_empty() {
            uids = self.find_letter(first.letter, false)?.into_iter().collect();
        }
        if uids.is_empty() {
            return Ok(Some(Moved::default()));
        }
        let moved = match first.kind {
            Kind::Mark | Kind::Unmark => {
                match self.imap.mark(&uids, &first.flags, first.kind == Kind::Mark) {
                    // Not every server lets one have words of one's own.
                    Err(Trouble::No(_)) if first.flags.starts_with('$') => Ok(Moved::default()),
                    result => result.map(|()| Moved::default()),
                }
            }
            Kind::Delete => self.imap.delete(&uids).map(|()| Moved::default()),
            Kind::Move | Kind::Copy => {
                let Some(target) = target else { return Ok(Some(Moved::default())) };
                if first.kind == Kind::Move {
                    self.imap.move_to(&uids, &target.path)
                } else {
                    self.imap.copy_to(&uids, &target.path)
                }
            }
            Kind::Append => Ok(Moved::default()),
        };
        moved.map(Some)
    }

    /// Opens a folder for its UIDs. Returns whether the server has numbered it anew, so that all that was
    /// known by them has to be found again.
    pub(super) fn enter(&mut self, folder: &Folder) -> Result<bool, Trouble> {
        let validity = self.imap.enter(&folder.path)?;
        if validity == folder.validity {
            return Ok(false);
        }
        self.write(|db| accounts::note_validity(db, folder.id, validity))
    }

    /// Finds a letter whose UID nobody has told yet, in the open folder. Another letter can have the same
    /// id. That it `is_ours` means that nobody else could give it to one.
    pub(super) fn find_letter(
        &mut self,
        letter: i64,
        is_ours: bool,
    ) -> Result<Option<u32>, Trouble> {
        let Some(wanted) = self.engine.store.read(|db| identity(db, letter))? else {
            return Ok(None);
        };
        let Some(id) = wanted.message_id else { return Ok(None) };
        let mut found = self.imap.with_id(&id)?;
        found.retain(|it| {
            let read = read_letter(&it.bytes);
            read.message_id == id && (is_ours || mark_of(&read) == wanted.mark)
        });
        // They are all the same letter, so one is enough.
        let best = found.iter().max_by_key(|it| (it.size == wanted.size, it.uid));
        Ok(best.map(|it| it.uid))
    }

    /// Puts a letter that was sent into its folder, unless the server did that itself.
    fn append(&mut self, task: &Task, folder: &Folder) -> Result<Moved, Trouble> {
        if let Some(uid) = self.find_letter(task.letter, true)? {
            let validity = self.imap.enter(&folder.path)?;
            return Ok(Moved { validity, uids: vec![(0, uid)] });
        }
        let (raw, about) = self
            .engine
            .store
            .read(|db| Ok((raws::get(db, task.letter)?, identity(db, task.letter)?)))?;
        let (Some(raw), Some(about)) = (raw, about) else { return Ok(Moved::default()) };
        self.imap.append(&folder.path, "\\Seen", about.at_ms, &raw)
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
