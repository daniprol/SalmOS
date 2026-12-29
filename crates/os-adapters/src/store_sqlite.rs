//! The memory of the OS in one SQLite file: the event bus, the undo history, the journal of the
//! agents, the timers, the calls to language models and the settings. It behaves exactly like `os_core::InMemoryEventStore`,
//! but everything is still there after a restart.
//!
//! JSON values are stored as text, so that you can read the file with any SQLite program.

use std::path::Path;

use os_core::{
    Actor, Change, EventRecord, EventStore, JournalStep, LlmCall, Message, OsError, Run, Timer,
};
use rusqlite::{Connection, OptionalExtension, Row, params};
use serde_json::Value;

mod rows;
mod schema;

use rows::{journal_step, json, llm_call, message, number, timer, to_integer, word};
use schema::create_schema;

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
            "INSERT INTO changes (seq, at_ms, actor, window_id, label, why, run, kind)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                to_integer(change.seq),
                to_integer(change.at_ms),
                change.actor.to_string(),
                change.window_id,
                change.label,
                change.why,
                change.run,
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
            "SELECT seq, at_ms, actor, window_id, label, why, run, kind FROM changes
             ORDER BY position",
            [],
            |row| {
                Ok(Change {
                    seq: number(row, 0)?,
                    at_ms: number(row, 1)?,
                    actor: Actor::from(row.get::<_, String>(2)?),
                    window_id: row.get(3)?,
                    label: row.get(4)?,
                    why: row.get(5)?,
                    run: row.get(6)?,
                    kind: json(row, 7)?,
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

    fn put_run(&mut self, run: &Run) -> Result<(), OsError> {
        self.write(
            "INSERT INTO agent_runs (id, run) VALUES (?1, ?2)
             ON CONFLICT (id) DO UPDATE SET run = excluded.run",
            params![run.id, serde_json::to_string(run)?],
        )
    }

    fn runs(&self) -> Result<Vec<Run>, OsError> {
        self.read("SELECT run FROM agent_runs ORDER BY number", [], |row| json(row, 0))
    }

    fn remove_run(&mut self, id: &str) -> Result<(), OsError> {
        self.write("DELETE FROM agent_steps WHERE task_id = ?1", [id])?;
        self.write("DELETE FROM agent_runs WHERE id = ?1", [id])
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

    fn next_timer_ms(&self) -> Result<Option<u64>, OsError> {
        let next = self
            .read("SELECT due_ms FROM timers ORDER BY due_ms LIMIT 1", [], |row| number(row, 0))?;
        Ok(next.first().copied())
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

    fn add_llm_call(&mut self, call: &LlmCall) -> Result<(), OsError> {
        let usage = &call.usage;
        self.write(
            "INSERT INTO llm_calls (at_ms, window_id, task_id, tier, provider, model, input_tokens,
                cached_tokens, cache_write_tokens, output_tokens, cost_usd, first_token_ms,
                latency_ms, status)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
            params![
                to_integer(call.at_ms),
                call.window_id,
                call.task_id,
                word(&usage.tier)?,
                usage.provider,
                usage.model,
                to_integer(usage.input_tokens),
                to_integer(usage.cached_tokens),
                to_integer(usage.cache_write_tokens),
                to_integer(usage.output_tokens),
                usage.cost_usd,
                usage.first_token_ms.map(to_integer),
                to_integer(usage.latency_ms),
                word(&usage.status)?
            ],
        )
    }

    fn llm_calls_since(&self, at_ms: u64) -> Result<Vec<LlmCall>, OsError> {
        self.read(
            "SELECT at_ms, window_id, task_id, tier, provider, model, input_tokens, cached_tokens,
                cache_write_tokens, output_tokens, cost_usd, first_token_ms, latency_ms, status
             FROM llm_calls WHERE at_ms >= ?1 ORDER BY at_ms, id",
            [to_integer(at_ms)],
            llm_call,
        )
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

fn store_error(error: rusqlite::Error) -> OsError {
    OsError::Store(error.to_string())
}

#[cfg(test)]
mod tests;
