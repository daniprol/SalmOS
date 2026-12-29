//! The tables of the SQLite file, and how a file from an older SalmOS gets them.

use os_core::OsError;
use rusqlite::{Connection, TransactionBehavior};

use super::store_error;

/// Goes up by one whenever `SCHEMA` changes, or an older SalmOS can't read what is in the tables, such as a new kind of
/// change in the history. Then the older one says so. SQLite keeps it in the file as `user_version`.
pub const SCHEMA_VERSION: i64 = 6;

pub const SCHEMA: &str = "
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
    why       TEXT, -- NULL when a person did it, or when it is not known
    run       TEXT, -- the id in agent_runs, or NULL when no agent did it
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

/// New in version 3. A new file gets it together with `SCHEMA`.
const LLM_CALLS: &str = "
CREATE TABLE llm_calls (
    id                 INTEGER PRIMARY KEY,
    at_ms              INTEGER NOT NULL,
    window_id          TEXT NOT NULL,
    task_id            TEXT, -- NULL for a suggestion
    tier               TEXT NOT NULL, -- bouncer or architect
    provider           TEXT NOT NULL,
    model              TEXT NOT NULL,
    input_tokens       INTEGER NOT NULL, -- with the two below
    cached_tokens      INTEGER NOT NULL,
    cache_write_tokens INTEGER NOT NULL,
    output_tokens      INTEGER NOT NULL,
    cost_usd           REAL, -- NULL when nobody knows the price
    first_token_ms     INTEGER, -- NULL when the answer came in one piece
    latency_ms         INTEGER NOT NULL,
    status             TEXT NOT NULL -- ok, error or budget_blocked
);
CREATE INDEX llm_calls_by_time ON llm_calls (at_ms);
";

/// From version 1, where only the label said who did something, and only when it was not the person.
const FROM_VERSION_1: &str = "
ALTER TABLE changes ADD COLUMN actor TEXT NOT NULL DEFAULT 'human';
UPDATE changes SET actor = 'agent:salmos' WHERE label LIKE '%the agent%';
";

/// Up to version 3, nobody remembered what the agent did something for.
const FROM_VERSION_3: &str = "ALTER TABLE changes ADD COLUMN why TEXT;";

/// Up to version 4, only the latest requests were remembered, and nobody knew which one led to a
/// change.
const FROM_VERSION_4: &str = "ALTER TABLE changes ADD COLUMN run TEXT;";

/// New in version 5. A new file gets it together with `SCHEMA`.
const AGENT_RUNS: &str = "
CREATE TABLE agent_runs (
    number INTEGER PRIMARY KEY,
    id     TEXT NOT NULL UNIQUE,
    run    TEXT NOT NULL
);
";

/// Creates the tables in a new file, and brings an older one up to date. Leaves a file from a newer
/// SalmOS untouched.
pub fn create_schema(db: &mut Connection) -> Result<(), OsError> {
    let transaction =
        db.transaction_with_behavior(TransactionBehavior::Immediate).map_err(store_error)?;
    let version: i64 = transaction
        .pragma_query_value(None, "user_version", |row| row.get(0))
        .map_err(store_error)?;
    let changes: &[&str] = match version {
        0 => &[SCHEMA, LLM_CALLS, AGENT_RUNS],
        1 => &[FROM_VERSION_1, LLM_CALLS, FROM_VERSION_3, FROM_VERSION_4, AGENT_RUNS],
        2 => &[LLM_CALLS, FROM_VERSION_3, FROM_VERSION_4, AGENT_RUNS],
        3 => &[FROM_VERSION_3, FROM_VERSION_4, AGENT_RUNS],
        4 => &[FROM_VERSION_4, AGENT_RUNS],
        5 | SCHEMA_VERSION => &[],
        _ => {
            return Err(OsError::Store(format!(
                "this file was made by a newer SalmOS (its schema is {version}, and this \
                 version understands {SCHEMA_VERSION}). Please update SalmOS"
            )));
        }
    };
    for change in changes {
        transaction.execute_batch(change).map_err(store_error)?;
    }
    if version != SCHEMA_VERSION {
        transaction.pragma_update(None, "user_version", SCHEMA_VERSION).map_err(store_error)?;
    }
    transaction.commit().map_err(store_error)
}
