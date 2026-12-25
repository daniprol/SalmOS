//! The memory of the OS in one SQLite file: the event bus, the undo history, the journal of the
//! agents, the timers and the settings. It behaves exactly like `os_core::InMemoryEventStore`,
//! but everything is still there after a restart.
//!
//! JSON values are stored as text, so that you can read the file with any SQLite program.

use std::path::Path;

use os_core::{Actor, Change, EventRecord, EventStore, JournalStep, Message, OsError, Timer};
use rusqlite::types::Type;
use rusqlite::{Connection, OptionalExtension, Row, TransactionBehavior, params};
use serde::de::DeserializeOwned;
use serde_json::Value;

/// Goes up by one whenever `SCHEMA` changes. SQLite keeps it in the file as `user_version`.
const SCHEMA_VERSION: i64 = 2;

const SCHEMA: &str = "
CREATE TABLE events (
    seq       INTEGER PRIMARY KEY,
    at_ms     INTEGER NOT NULL,
    actor     TEXT NOT NULL,
    window_id TEXT NOT NULL,
    msg_type  TEXT NOT NULL,
    payload   TEXT NOT NULL
);
CREATE TABLE changes (
    position  INTEGER PRIMARY KEY, -- grows by 1. The first ones are gone in a long history
    seq       INTEGER NOT NULL,
    at_ms     INTEGER NOT NULL,
    actor     TEXT NOT NULL,
    window_id TEXT NOT NULL,
    label     TEXT NOT NULL,
    kind      TEXT NOT NULL
);
CREATE TABLE agent_steps (
    task_id TEXT NOT NULL,
    step    INTEGER NOT NULL,
    call    TEXT NOT NULL,
    result  TEXT, -- NULL until the call finished
    PRIMARY KEY (task_id, step)
);
CREATE TABLE timers (
    id        INTEGER PRIMARY KEY AUTOINCREMENT, -- never used twice
    due_ms    INTEGER NOT NULL,
    actor     TEXT NOT NULL,
    window_id TEXT NOT NULL,
    msg_type  TEXT NOT NULL,
    payload   TEXT NOT NULL
);
CREATE INDEX timers_by_due ON timers (due_ms);
CREATE TABLE settings (
    key   TEXT PRIMARY KEY,
    value TEXT NOT NULL
);
";

/// From version 1, where only the label said who did something, and only when it was not the person.
const FROM_VERSION_1: &str = "
ALTER TABLE changes ADD COLUMN actor TEXT NOT NULL DEFAULT 'human';
UPDATE changes SET actor = 'agent:salmos' WHERE label LIKE '%the agent%';
";

/// An [`EventStore`] in a SQLite file.
#[derive(Debug)]
pub struct SqliteEventStore {
    db: Connection,
}

impl SqliteEventStore {
    /// Opens the store at `path`. Creates the file and its folders when they don't exist.
    pub fn open(path: &Path) -> Result<Self, OsError> {
        if let Some(folder) = path.parent() {
            std::fs::create_dir_all(folder)
                .map_err(|error| OsError::Store(format!("{}: {error}", folder.display())))?;
        }
        let db = Connection::open(path)
            .map_err(|error| OsError::Store(format!("{}: {error}", path.display())))?;
        Self::prepare(db)
    }

    /// A store that forgets everything when it is dropped.
    pub fn in_memory() -> Result<Self, OsError> {
        Self::prepare(Connection::open_in_memory().map_err(store_error)?)
    }

    fn prepare(mut db: Connection) -> Result<Self, OsError> {
        create_schema(&mut db)?;
        // After a power cut the last few events may be missing, but the file is never damaged.
        db.execute_batch("PRAGMA journal_mode = WAL; PRAGMA synchronous = NORMAL;")
            .map_err(store_error)?;
        Ok(SqliteEventStore { db })
    }

    /// Runs a query and turns each row into a `T`.
    fn read<T>(
        &self,
        sql: &str,
        params: impl rusqlite::Params,
        from_row: fn(&Row) -> rusqlite::Result<T>,
    ) -> Result<Vec<T>, OsError> {
        let mut statement = self.db.prepare_cached(sql).map_err(store_error)?;
        let rows = statement.query_map(params, from_row).map_err(store_error)?;
        rows.collect::<rusqlite::Result<_>>().map_err(store_error)
    }

    /// Runs a statement that returns no rows.
    fn write(&self, sql: &str, params: impl rusqlite::Params) -> Result<(), OsError> {
        let mut statement = self.db.prepare_cached(sql).map_err(store_error)?;
        statement.execute(params).map_err(store_error)?;
        Ok(())
    }
}

/// Creates the tables in a new file, and brings an older one up to date. Leaves a file from a newer SalmOS untouched.
fn create_schema(db: &mut Connection) -> Result<(), OsError> {
    let transaction =
        db.transaction_with_behavior(TransactionBehavior::Immediate).map_err(store_error)?;
    let version: i64 = transaction
        .pragma_query_value(None, "user_version", |row| row.get(0))
        .map_err(store_error)?;
    match version {
        SCHEMA_VERSION => {}
        0 | 1 => {
            let change = if version == 0 { SCHEMA } else { FROM_VERSION_1 };
            transaction.execute_batch(change).map_err(store_error)?;
            transaction.pragma_update(None, "user_version", SCHEMA_VERSION).map_err(store_error)?;
        }
        _ => {
            return Err(OsError::Store(format!(
                "this file was made by a newer SalmOS (its schema is {version}, and this \
                 version understands {SCHEMA_VERSION}). Please update SalmOS"
            )));
        }
    }
    transaction.commit().map_err(store_error)
}

impl EventStore for SqliteEventStore {
    fn append(&mut self, at_ms: u64, message: &Message) -> Result<EventRecord, OsError> {
        self.write(
            "INSERT INTO events (at_ms, actor, window_id, msg_type, payload)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                to_integer(at_ms),
                message.actor.to_string(),
                message.window_id,
                message.msg_type,
                message.payload.to_string()
            ],
        )?;
        let seq = self.db.last_insert_rowid() as u64;
        Ok(EventRecord { seq, at_ms, message: message.clone() })
    }

    fn events_since(&self, seq: u64) -> Result<Vec<EventRecord>, OsError> {
        self.read(
            "SELECT seq, at_ms, actor, window_id, msg_type, payload
             FROM events WHERE seq > ?1 ORDER BY seq",
            [to_integer(seq)],
            |row| {
                Ok(EventRecord {
                    seq: number(row, 0)?,
                    at_ms: number(row, 1)?,
                    message: message(row, 2)?,
                })
            },
        )
    }

    fn keep_events(&mut self, count: usize) -> Result<(), OsError> {
        self.write(
            "DELETE FROM events WHERE seq <= (SELECT MAX(seq) FROM events) - ?1",
            [to_integer(count as u64)],
        )
    }

    fn push_change(&mut self, change: &Change) -> Result<(), OsError> {
        self.write(
            "INSERT INTO changes (seq, at_ms, actor, window_id, label, kind)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                to_integer(change.seq),
                to_integer(change.at_ms),
                change.actor.to_string(),
                change.window_id,
                change.label,
                serde_json::to_string(&change.kind)?
            ],
        )
    }

    fn truncate_changes(&mut self, len: usize) -> Result<(), OsError> {
        self.write(
            "DELETE FROM changes WHERE position >= ?1 + (SELECT MIN(position) FROM changes)",
            [to_integer(len as u64)],
        )
    }

    fn drop_oldest_changes(&mut self, count: usize) -> Result<(), OsError> {
        self.write(
            "DELETE FROM changes WHERE position < ?1 + (SELECT MIN(position) FROM changes)",
            [to_integer(count as u64)],
        )
    }

    fn changes(&self) -> Result<Vec<Change>, OsError> {
        self.read(
            "SELECT seq, at_ms, actor, window_id, label, kind FROM changes ORDER BY position",
            [],
            |row| {
                Ok(Change {
                    seq: number(row, 0)?,
                    at_ms: number(row, 1)?,
                    actor: Actor::from(row.get::<_, String>(2)?),
                    window_id: row.get(3)?,
                    label: row.get(4)?,
                    kind: json(row, 5)?,
                })
            },
        )
    }

    fn put_step(&mut self, step: &JournalStep) -> Result<(), OsError> {
        let result = step.result.as_ref().map(serde_json::to_string).transpose()?;
        self.write(
            "INSERT OR REPLACE INTO agent_steps (task_id, step, call, result)
             VALUES (?1, ?2, ?3, ?4)",
            params![step.task_id, step.step, serde_json::to_string(&step.call)?, result],
        )
    }

    fn steps(&self, task_id: &str) -> Result<Vec<JournalStep>, OsError> {
        self.read(
            "SELECT task_id, step, call, result FROM agent_steps WHERE task_id = ?1 ORDER BY step",
            [task_id],
            journal_step,
        )
    }

    fn unfinished_steps(&self) -> Result<Vec<JournalStep>, OsError> {
        self.read(
            "SELECT task_id, step, call, result FROM agent_steps
             WHERE result IS NULL ORDER BY task_id, step",
            [],
            journal_step,
        )
    }

    fn add_timer(&mut self, due_ms: u64, message: &Message) -> Result<Timer, OsError> {
        self.write(
            "INSERT INTO timers (due_ms, actor, window_id, msg_type, payload)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                to_integer(due_ms),
                message.actor.to_string(),
                message.window_id,
                message.msg_type,
                message.payload.to_string()
            ],
        )?;
        let id = self.db.last_insert_rowid() as u64;
        Ok(Timer { id, due_ms, message: message.clone() })
    }

    fn take_due_timers(&mut self, now_ms: u64, max: usize) -> Result<Vec<Timer>, OsError> {
        // The transaction keeps the timers in the file when one of them can't be read.
        let transaction = self.db.unchecked_transaction().map_err(store_error)?;
        let mut due = self.read(
            "DELETE FROM timers WHERE id IN
                (SELECT id FROM timers WHERE due_ms <= ?1 ORDER BY due_ms, id LIMIT ?2)
             RETURNING id, due_ms, actor, window_id, msg_type, payload",
            [to_integer(now_ms), to_integer(max as u64)],
            timer,
        )?;
        transaction.commit().map_err(store_error)?;
        due.sort_by_key(|timer| (timer.due_ms, timer.id));
        Ok(due)
    }

    fn timers_of(&self, window_id: &str) -> Result<Vec<Timer>, OsError> {
        self.read(
            "SELECT id, due_ms, actor, window_id, msg_type, payload
             FROM timers WHERE window_id = ?1 ORDER BY due_ms, id",
            [window_id],
            timer,
        )
    }

    fn remove_timers_of(&mut self, window_id: &str) -> Result<(), OsError> {
        self.write("DELETE FROM timers WHERE window_id = ?1", [window_id])
    }

    fn set_value(&mut self, key: &str, value: &Value) -> Result<(), OsError> {
        self.write(
            "INSERT OR REPLACE INTO settings (key, value) VALUES (?1, ?2)",
            params![key, value.to_string()],
        )
    }

    fn value(&self, key: &str) -> Result<Option<Value>, OsError> {
        self.db
            .query_row("SELECT value FROM settings WHERE key = ?1", [key], |row| json(row, 0))
            .optional()
            .map_err(store_error)
    }
}

/// SQLite integers are signed. A time too large for them means "never", and stays so.
fn to_integer(number: u64) -> i64 {
    i64::try_from(number).unwrap_or(i64::MAX)
}

fn number(row: &Row, column: usize) -> rusqlite::Result<u64> {
    row.get::<_, i64>(column).map(|number| number as u64)
}

/// Reads a message from four columns: actor, window id, message type and payload.
fn message(row: &Row, first_column: usize) -> rusqlite::Result<Message> {
    let actor: String = row.get(first_column)?;
    Ok(Message {
        actor: actor.into(),
        window_id: row.get(first_column + 1)?,
        msg_type: row.get(first_column + 2)?,
        payload: json(row, first_column + 3)?,
    })
}

fn timer(row: &Row) -> rusqlite::Result<Timer> {
    Ok(Timer { id: number(row, 0)?, due_ms: number(row, 1)?, message: message(row, 2)? })
}

fn journal_step(row: &Row) -> rusqlite::Result<JournalStep> {
    let finished = row.get_ref(3)?.data_type() != Type::Null;
    Ok(JournalStep {
        task_id: row.get(0)?,
        step: row.get(1)?,
        call: json(row, 2)?,
        result: if finished { Some(json(row, 3)?) } else { None },
    })
}

fn json<T: DeserializeOwned>(row: &Row, column: usize) -> rusqlite::Result<T> {
    let text = row.get_ref(column)?.as_str()?;
    serde_json::from_str(text).map_err(|error| {
        rusqlite::Error::FromSqlConversionFailure(column, Type::Text, Box::new(error))
    })
}

fn store_error(error: rusqlite::Error) -> OsError {
    OsError::Store(error.to_string())
}

#[cfg(test)]
mod tests;
