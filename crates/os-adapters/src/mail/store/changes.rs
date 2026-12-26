//! What the person does with conversations. It counts here at once, and becomes tasks for the server.

use os_core::mail::{FolderRole, MailChange};
use os_core::{OsError, tr};
use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};

use super::accounts::{self, Folder};
use super::shelves::{self, bit, bit_of};
use super::tasks::{self, Kind, Task};
use super::{integer, letters, row, rows, run};
use crate::mail::imap::flag;

mod folders;

pub use folders::made_here;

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
}

/// Where a letter is.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Spot {
    pub folder: i64,
    pub uid: Option<u32>,
    pub flags: u8,
    pub bit: i64,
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

/// Changes conversations. Returns the id to undo it, if there is something to undo.
pub fn change(
    db: &Connection,
    threads: &[i64],
    change: &MailChange,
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
        work.carry_out(thread, change)?;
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

/// Where a letter is, for changes and for undoing them.
pub fn spots(db: &Connection, letter: i64) -> Result<Vec<Spot>, OsError> {
    rows(
        db,
        "SELECT p.folder, p.uid, p.flags, f.role FROM places p JOIN folders f ON f.id = p.folder
         WHERE p.letter = ?1 ORDER BY p.id",
        [letter],
        |row| {
            let role = row.get::<_, Option<String>>(3)?.and_then(|role| super::from_word(&role));
            let (folder, uid, flags) = (row.get(0)?, row.get(1)?, row.get(2)?);
            Ok(Spot { folder, uid, flags, bit: bit_of(role) })
        },
    )
}

impl Work<'_> {
    fn carry_out(&mut self, thread: i64, change: &MailChange) -> Result<(), OsError> {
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
                self.move_all(&items, bit::INBOX, &archive)
            }
            MailChange::Inbox => {
                self.snooze(thread, None)?;
                self.to_inbox(&items)
            }
            MailChange::Spam => {
                self.snooze(thread, None)?;
                self.to_spam(&items)
            }
            MailChange::Trash => {
                self.snooze(thread, None)?;
                let trash = self.folder(FolderRole::Trash)?;
                self.move_all(&items, !bit::TRASH, &trash)
            }
            MailChange::Move(folder) => {
                self.snooze(thread, None)?;
                self.to_folder(&items, *folder)
            }
            MailChange::Snooze(until) => {
                let in_inbox = |it: &Item| it.spots.iter().any(|spot| spot.bit == bit::INBOX);
                if !items.iter().any(in_inbox) {
                    self.to_inbox(&items)?;
                }
                self.snooze(thread, Some(integer(*until)))
            }
            MailChange::Delete => self.delete(&items),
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

    /// Moves the letters of these kinds of folders to another folder.
    fn move_all(&mut self, items: &[Item], from: i64, to: &Folder) -> Result<(), OsError> {
        for item in items {
            let spots = item.spots.iter().filter(|spot| spot.bit & from != 0);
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
    fn delete(&mut self, items: &[Item]) -> Result<(), OsError> {
        let mut count = 0;
        for item in items {
            for spot in item.spots.iter().filter(|it| it.bit & (bit::TRASH | bit::SPAM) != 0) {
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

/// What the server calls a flag.
pub fn flag_name(flag: u8) -> &'static str {
    match flag {
        flag::READ => "\\Seen",
        flag::STAR => "\\Flagged",
        _ => "\\Answered",
    }
}

/// Only here, not on the server.
pub fn set_flag(db: &Connection, letter: i64, flag: u8, set: bool) -> Result<(), OsError> {
    set_letter_flag(db, letter, flag, set)?;
    let sql = if set {
        "UPDATE places SET flags = flags | ?2 WHERE letter = ?1"
    } else {
        "UPDATE places SET flags = flags & ~?2 WHERE letter = ?1"
    };
    run(db, sql, params![letter, flag]).map(|_| ())
}

/// The server says that these are the flags of a letter in one of its folders. Only what is not as it
/// was there before counts, because copies in two folders can have different ones.
pub fn set_flags_of_server(
    db: &Connection,
    letter: i64,
    folder: i64,
    uid: u32,
    flags: u8,
) -> Result<(), OsError> {
    let sql = "SELECT flags FROM places WHERE folder = ?1 AND uid = ?2";
    let before = row(db, sql, params![folder, uid], |row| row.get::<_, u8>(0))?.unwrap_or(flags);
    for bit in [flag::READ, flag::STAR, flag::ANSWERED] {
        if (before ^ flags) & bit != 0 {
            set_letter_flag(db, letter, bit, flags & bit != 0)?;
        }
    }
    let sql = "UPDATE places SET flags = ?3 WHERE folder = ?1 AND uid = ?2";
    run(db, sql, params![folder, uid, flags]).map(|_| ())
}

fn set_letter_flag(db: &Connection, letter: i64, flag: u8, set: bool) -> Result<(), OsError> {
    let (sql, value) = match flag {
        flag::READ => ("UPDATE letters SET unread = ?2 WHERE id = ?1", !set),
        flag::STAR => ("UPDATE letters SET starred = ?2 WHERE id = ?1", set),
        _ => ("UPDATE letters SET answered = ?2 WHERE id = ?1", set),
    };
    run(db, sql, params![letter, value]).map(|_| ())
}

pub fn set_snooze(
    db: &Connection,
    thread: i64,
    until: Option<i64>,
    back: Option<i64>,
) -> Result<(), OsError> {
    let sql = "UPDATE threads SET snoozed_ms = ?2, back_ms = ?3 WHERE id = ?1";
    run(db, sql, params![thread, until, back]).map(|_| ())
}

pub fn remove_place(db: &Connection, letter: i64, folder: i64) -> Result<(), OsError> {
    let sql = "DELETE FROM places WHERE letter = ?1 AND folder = ?2";
    run(db, sql, params![letter, folder]).map(|_| ())
}

pub fn add_place(
    db: &Connection,
    letter: i64,
    folder: i64,
    uid: Option<u32>,
    flags: u8,
    now_ms: u64,
) -> Result<(), OsError> {
    let sql =
        "INSERT INTO places (letter, folder, uid, flags, since_ms) VALUES (?1, ?2, ?3, ?4, ?5)
         ON CONFLICT (folder, uid) DO NOTHING";
    run(db, sql, params![letter, folder, uid, flags, integer(now_ms)]).map(|_| ())
}

/// Conversations that come back from snoozing now, on top of the inbox and unread. Returns them.
pub fn wake(db: &Connection, now_ms: u64) -> Result<Vec<i64>, OsError> {
    let sql = "SELECT id, snoozed_ms FROM threads WHERE snoozed_ms <= ?1 ORDER BY snoozed_ms";
    let due =
        rows(db, sql, [integer(now_ms)], |row| Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?)))?;
    let mut back = Vec::new();
    for (thread, at) in due {
        set_snooze(db, thread, None, Some(at))?;
        let sql = "SELECT 1 FROM letters WHERE thread = ?1 AND seen_in & ?2 != 0 LIMIT 1";
        // Somebody can have moved it on another computer.
        if row(db, sql, [thread, bit::INBOX], |_| Ok(()))?.is_some() {
            let undo = change(db, &[thread], &MailChange::Read(false), now_ms)?;
            run(db, "DELETE FROM changes WHERE id = ?1", [undo])?;
            back.push(thread);
        }
        shelves::refresh(db, thread)?;
    }
    Ok(back)
}

/// Marks a letter that was answered or passed on, here and on the server.
pub fn mark_answered(db: &Connection, letter: i64, flags: &str) -> Result<(), OsError> {
    let Some(account) = letters::account_of(db, letter)? else { return Ok(()) };
    if flags == flag_name(flag::ANSWERED) {
        set_flag(db, letter, flag::ANSWERED, true)?;
    }
    if let Some(spot) = spots(db, letter)?.first() {
        let flags = flags.into();
        let task = Task { flags, ..Task::new(letter, Kind::Mark, spot.folder, spot.uid) };
        tasks::add(db, &account, None, &task)?;
    }
    Ok(())
}
