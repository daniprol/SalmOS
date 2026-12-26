//! What the server has to do yet, in the order in which the person did it. It is in the database, so that
//! nothing is lost without a connection or after a restart.

use os_core::OsError;
use rusqlite::{Connection, Row, params};

use super::{row, rows, run};

/// Tasks that go to the server in one command at most.
const MOST_AT_ONCE: usize = 200;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Sets the flags.
    Mark,
    /// Takes the flags away.
    Unmark,
    Move,
    /// Also puts it into `target`, as another label.
    Copy,
    Delete,
    /// Puts a letter that is only here into `folder`.
    Append,
}

const NAMES: [(Kind, &str); 6] = [
    (Kind::Mark, "mark"),
    (Kind::Unmark, "unmark"),
    (Kind::Move, "move"),
    (Kind::Copy, "copy"),
    (Kind::Delete, "delete"),
    (Kind::Append, "append"),
];

#[derive(Debug, Clone, PartialEq)]
pub struct Task {
    pub id: i64,
    pub letter: i64,
    pub kind: Kind,
    pub folder: i64,
    pub uid: Option<u32>,
    pub target: Option<i64>,
    /// Such as `\Seen`.
    pub flags: String,
    pub tries: u32,
}

impl Task {
    pub fn new(letter: i64, kind: Kind, folder: i64, uid: Option<u32>) -> Self {
        let (id, target, flags, tries) = Default::default();
        Task { id, letter, kind, folder, uid, target, flags, tries }
    }

    /// The folder where the letter has a new place afterwards.
    pub fn place_after(&self) -> Option<i64> {
        match self.kind {
            Kind::Move | Kind::Copy => self.target,
            Kind::Append => Some(self.folder),
            _ => None,
        }
    }
}

pub fn add(
    db: &Connection,
    account: &str,
    change: Option<i64>,
    task: &Task,
) -> Result<i64, OsError> {
    let kind = NAMES.iter().find(|(kind, _)| *kind == task.kind).map(|(_, name)| *name);
    run(
        db,
        "INSERT INTO tasks (account, change, letter, kind, folder, uid, target, flags)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        params![account, change, task.letter, kind, task.folder, task.uid, task.target, task.flags],
    )?;
    Ok(db.last_insert_rowid())
}

/// Takes the next tasks that go in one command. They stay in the table until [`done`].
pub fn begin(db: &Connection, account: &str) -> Result<Vec<Task>, OsError> {
    let next = rows(
        db,
        "SELECT id, letter, kind, folder, uid, target, flags, tries FROM tasks
         WHERE account = ?1 ORDER BY id LIMIT ?2",
        params![account, MOST_AT_ONCE as i64],
        read,
    )?;
    let Some(first) = next.first().cloned() else { return Ok(next) };
    let is_same = |task: &Task| {
        let same = (task.kind, task.folder, task.target, &task.flags);
        same == (first.kind, first.folder, first.target, &first.flags)
            && task.uid.is_some() == first.uid.is_some()
    };
    // One without a UID needs a search first, and a letter goes one at a time.
    let most = if first.uid.is_none() || first.kind == Kind::Append { 1 } else { MOST_AT_ONCE };
    let batch: Vec<Task> = next.into_iter().take_while(is_same).take(most).collect();
    for task in &batch {
        run(db, "UPDATE tasks SET is_running = 1 WHERE id = ?1", [task.id])?;
    }
    Ok(batch)
}

fn read(row: &Row) -> rusqlite::Result<Task> {
    let kind: String = row.get(2)?;
    let kind = NAMES.iter().find(|(_, name)| *name == kind).map_or(Kind::Mark, |(kind, _)| *kind);
    Ok(Task {
        id: row.get(0)?,
        letter: row.get(1)?,
        kind,
        folder: row.get(3)?,
        uid: row.get(4)?,
        target: row.get(5)?,
        flags: row.get(6)?,
        tries: row.get(7)?,
    })
}

/// The server did it. `new_uid` is the UID of the letter in the folder where it is now.
pub fn done(db: &Connection, task: &Task, new_uid: Option<u32>) -> Result<(), OsError> {
    drop(db, task.id)?;
    let (Some(folder), Some(uid)) = (task.place_after(), new_uid) else { return Ok(()) };
    let sql = "UPDATE OR IGNORE places SET uid = ?3
         WHERE letter = ?1 AND folder = ?2 AND uid IS NULL";
    run(db, sql, params![task.letter, folder, uid])?;
    // It was here already, because the server told of it in between.
    let sql = "DELETE FROM places WHERE letter = ?1 AND folder = ?2 AND uid IS NULL";
    run(db, sql, params![task.letter, folder])?;
    let sql = "UPDATE tasks SET uid = ?3 WHERE letter = ?1 AND folder = ?2 AND uid IS NULL";
    run(db, sql, params![task.letter, folder, uid]).map(|_| ())
}

/// It did not work. It is tried again, but the person can take it back again until then.
pub fn failed(db: &Connection, task: &Task) -> Result<(), OsError> {
    let sql = "UPDATE tasks SET tries = tries + 1, is_running = 0 WHERE id = ?1";
    run(db, sql, [task.id]).map(|_| ())
}

pub fn drop(db: &Connection, id: i64) -> Result<(), OsError> {
    run(db, "DELETE FROM tasks WHERE id = ?1", [id]).map(|_| ())
}

/// Takes a task back that nobody has begun with. Returns whether that was possible.
pub fn take_back(db: &Connection, id: i64) -> Result<bool, OsError> {
    let sql = "DELETE FROM tasks WHERE id = ?1 AND is_running = 0";
    Ok(run(db, sql, [id])? > 0)
}

/// Whether the server doesn't know yet what the person did with a letter. What the server says about it
/// is older then.
pub fn is_waiting(db: &Connection, letter: i64) -> Result<bool, OsError> {
    let sql = "SELECT 1 FROM tasks WHERE letter = ?1 LIMIT 1";
    Ok(row(db, sql, [letter], |_| Ok(()))?.is_some())
}

/// Whether a letter leaves a folder as soon as the server hears of it.
pub fn leaves(db: &Connection, letter: i64, folder: i64) -> Result<bool, OsError> {
    let sql = "SELECT 1 FROM tasks WHERE letter = ?1 AND folder = ?2
         AND kind IN ('move', 'delete') LIMIT 1";
    Ok(row(db, sql, [letter, folder], |_| Ok(()))?.is_some())
}
