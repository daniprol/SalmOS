//! What the person does with conversations. It counts here at once, and becomes tasks for the server.

use os_core::mail::{FolderRole, MailChange, MailPlace};
use os_core::{OsError, tr};
use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};

use super::accounts::{self, Folder};
use super::marks::{Spot, add_place, flag_name, remove_place, set_flag, set_snooze, spots};
use super::shelves::{self, bit};
use super::tasks::{self, Kind, Task};
use super::{integer, row, rows, run};
use crate::mail::imap::flag;

mod folders;
mod reminding;
mod scope;

pub use folders::{folder_for, made_here};
use scope::Scope;

/// One thing that a change did, for [`super::undo`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Step {
    Mark {
        letter: i64,
        flag: u8,
        set: bool,
        tasks: Vec<i64>,
    },
    /// `dropped` are other labels that the letter lost with it.
    Move {
        letter: i64,
        from: Spot,
        to: i64,
        is_new_there: bool,
        dropped: Vec<Spot>,
        task: i64,
    },
    /// Another label.
    Copy {
        letter: i64,
        to: i64,
        task: i64,
    },
    Snooze {
        thread: i64,
        before: Option<i64>,
        back: Option<i64>,
    },
    /// A letter that comes back when nobody answers.
    Remind {
        letter: i64,
        before: (i64, bool),
    },
}

/// A letter of the conversation that is changed.
struct Item {
    letter: i64,
    is_own: bool,
    unread: bool,
    starred: bool,
    spots: Vec<Spot>,
}

/// What belongs to one change of one account.
struct Work<'a> {
    db: &'a Connection,
    account: String,
    has_labels: bool,
    change: i64,
    now_ms: u64,
    steps: Vec<Step>,
}

/// Changes conversations, or their letters in `place`, see [`scope`]. Returns the id to undo it, if there
/// is something to undo.
pub fn change(
    db: &Connection,
    threads: &[i64],
    change: &MailChange,
    place: Option<MailPlace>,
    now_ms: u64,
) -> Result<Option<i64>, OsError> {
    let sql = "INSERT INTO changes (at_ms, steps) VALUES (?1, '[]')";
    run(db, sql, [integer(now_ms)])?;
    let id = db.last_insert_rowid();
    let mut steps = Vec::new();
    for thread in threads {
        let thread = super::threads::current(db, *thread)?;
        let sql = "SELECT account FROM threads WHERE id = ?1";
        let Some(account) = row(db, sql, [thread], |row| row.get::<_, String>(0))? else {
            continue;
        };
        let has_labels = accounts::has_labels(db, &account)?;
        let mut work = Work { db, account, has_labels, change: id, now_ms, steps };
        work.carry_out(thread, change, place)?;
        steps = work.steps;
        shelves::refresh(db, thread)?;
    }
    if steps.is_empty() {
        run(db, "DELETE FROM changes WHERE id = ?1", [id])?;
        return Ok(None);
    }
    let sql = "UPDATE changes SET steps = ?2 WHERE id = ?1";
    run(db, sql, params![id, serde_json::to_string(&steps)?])?;
    Ok(Some(id))
}

impl Work<'_> {
    fn carry_out(
        &mut self,
        thread: i64,
        change: &MailChange,
        place: Option<MailPlace>,
    ) -> Result<(), OsError> {
        let mut items = rows(
            self.db,
            "SELECT id, is_own, unread, starred FROM letters WHERE thread = ?1 ORDER BY at_ms, id",
            [thread],
            |row| {
                let (letter, is_own, spots) = (row.get(0)?, row.get(1)?, Vec::new());
                Ok(Item { letter, is_own, unread: row.get(2)?, starred: row.get(3)?, spots })
            },
        )?;
        for item in &mut items {
            item.spots = spots(self.db, item.letter)?;
        }
        items.retain(|item| !item.spots.is_empty());
        let scope = Scope::of(&mut items, place, self.has_labels);
        if self.change_reminders(thread, change, &items)? {
            return Ok(());
        }
        match change {
            MailChange::Read(true) => items
                .iter()
                .filter(|it| it.unread)
                .try_for_each(|it| self.mark(it, flag::READ, true)),
            MailChange::Read(false) => {
                let latest = items.iter().rev().find(|item| !item.is_own).or(items.last());
                latest.map_or(Ok(()), |item| self.mark(item, flag::READ, false))
            }
            MailChange::Star(true) => {
                let latest = items.iter().rev().find(|item| !item.is_own).or(items.last());
                latest.map_or(Ok(()), |item| self.mark(item, flag::STAR, true))
            }
            MailChange::Star(false) => items
                .iter()
                .filter(|item| item.starred)
                .try_for_each(|item| self.mark(item, flag::STAR, false)),
            MailChange::Archive => {
                self.snooze(thread, None)?;
                let role = if self.has_labels { FolderRole::All } else { FolderRole::Archive };
                let archive = self.folder(role)?;
                let has_labels = self.has_labels;
                self.move_all(&items, &|spot| scope.goes_to_archive(spot, has_labels), &archive)
            }
            MailChange::Inbox => {
                self.snooze(thread, None)?;
                self.put_in_inbox(&items, &scope)
            }
            MailChange::Spam => {
                self.snooze(thread, None)?;
                self.put_in_spam(&items, &scope)
            }
            MailChange::Trash => {
                self.snooze(thread, None)?;
                let trash = self.folder(FolderRole::Trash)?;
                self.move_all(&items, &|spot| scope.shows(spot, !bit::TRASH), &trash)
            }
            MailChange::Move(folder) => {
                self.snooze(thread, None)?;
                self.put_in_folder(&items, &scope, *folder)
            }
            MailChange::Snooze(until) => {
                let in_inbox = |it: &Item| it.spots.iter().any(|spot| spot.bit == bit::INBOX);
                if !items.iter().any(in_inbox) {
                    self.put_in_inbox(&items, &scope)?;
                }
                self.snooze(thread, Some(integer(*until)))
            }
            MailChange::Delete => self.delete(&items, &scope),
            MailChange::StopWaiting => Ok(()),
        }
    }

    fn mark(&mut self, item: &Item, flag: u8, set: bool) -> Result<(), OsError> {
        set_flag(self.db, item.letter, flag, set)?;
        let mut tasks = Vec::new();
        // With labels it is the same letter everywhere.
        let most = if self.has_labels { 1 } else { usize::MAX };
        for spot in item.spots.iter().take(most) {
            let kind = if set { Kind::Mark } else { Kind::Unmark };
            let flags = flag_name(flag).into();
            let task = Task { flags, ..Task::new(item.letter, kind, spot.folder, spot.uid) };
            tasks.push(tasks::add(self.db, &self.account, Some(self.change), &task)?);
        }
        self.steps.push(Step::Mark { letter: item.letter, flag, set, tasks });
        Ok(())
    }

    fn snooze(&mut self, thread: i64, until: Option<i64>) -> Result<(), OsError> {
        let sql = "SELECT snoozed_ms, back_ms FROM threads WHERE id = ?1";
        let known = row(self.db, sql, [thread], |row| Ok((row.get(0)?, row.get(1)?)))?;
        let (before, back) = known.unwrap_or((None, None));
        if before == until {
            return Ok(());
        }
        set_snooze(self.db, thread, until, None)?;
        self.steps.push(Step::Snooze { thread, before, back });
        Ok(())
    }

    /// Moves the letters from these spots to another folder.
    fn move_all(
        &mut self,
        items: &[Item],
        is_from: &dyn Fn(&Spot) -> bool,
        to: &Folder,
    ) -> Result<(), OsError> {
        for item in items {
            let spots = item.spots.iter().filter(|spot| is_from(spot));
            // With labels, all others go with the first one, and are not there anymore.
            let most = if self.has_labels { 1 } else { usize::MAX };
            spots.take(most).try_for_each(|spot| self.move_letter(item, spot, to))?;
        }
        Ok(())
    }

    fn move_letter(&mut self, item: &Item, from: &Spot, to: &Folder) -> Result<(), OsError> {
        if from.folder == to.id {
            return Ok(());
        }
        let letter = item.letter;
        remove_place(self.db, letter, from.folder)?;
        let loses_all = matches!(to.role, Some(FolderRole::Trash | FolderRole::Spam));
        let mut dropped = Vec::new();
        if self.has_labels && loses_all {
            let others = item.spots.iter().filter(|spot| spot.folder != from.folder);
            dropped = others.filter(|spot| spot.folder != to.id).cloned().collect();
            for spot in &dropped {
                remove_place(self.db, letter, spot.folder)?;
            }
        }
        let is_new_there = !item.spots.iter().any(|spot| spot.folder == to.id);
        if is_new_there {
            add_place(self.db, letter, to.id, None, from.flags, self.now_ms)?;
        }
        let task =
            Task { target: Some(to.id), ..Task::new(letter, Kind::Move, from.folder, from.uid) };
        let task = tasks::add(self.db, &self.account, Some(self.change), &task)?;
        let (from, to) = (from.clone(), to.id);
        self.steps.push(Step::Move { letter, from, to, is_new_there, dropped, task });
        Ok(())
    }

    fn copy_letter(&mut self, item: &Item, to: &Folder) -> Result<(), OsError> {
        let Some(from) =
            item.spots.first().filter(|_| !item.spots.iter().any(|spot| spot.folder == to.id))
        else {
            return Ok(());
        };
        add_place(self.db, item.letter, to.id, None, from.flags, self.now_ms)?;
        let task = Task {
            target: Some(to.id),
            ..Task::new(item.letter, Kind::Copy, from.folder, from.uid)
        };
        let task = tasks::add(self.db, &self.account, Some(self.change), &task)?;
        self.steps.push(Step::Copy { letter: item.letter, to: to.id, task });
        Ok(())
    }

    /// For ever, and only out of the trash and the spam.
    fn delete(&mut self, items: &[Item], scope: &Scope) -> Result<(), OsError> {
        let mut count = 0;
        for item in items {
            for spot in item.spots.iter().filter(|it| scope.shows(it, bit::TRASH | bit::SPAM)) {
                remove_place(self.db, item.letter, spot.folder)?;
                let task = Task::new(item.letter, Kind::Delete, spot.folder, spot.uid);
                tasks::add(self.db, &self.account, None, &task)?;
                count += 1;
            }
        }
        if count == 0 {
            let text = tr("only what is in the trash or in spam can be deleted for ever");
            return Err(OsError::Invalid(text.into()));
        }
        Ok(())
    }
}
