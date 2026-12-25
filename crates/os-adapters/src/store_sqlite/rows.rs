//! Turns the rows of the tables into the types of `os_core`, and values into columns.

use os_core::{JournalStep, LlmCall, Message, OsError, Timer, Usage};
use rusqlite::Row;
use rusqlite::types::Type;
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

/// SQLite integers are signed. A time too large for them means "never", and stays so.
pub fn to_integer(number: u64) -> i64 {
    i64::try_from(number).unwrap_or(i64::MAX)
}

pub fn number(row: &Row, column: usize) -> rusqlite::Result<u64> {
    row.get::<_, i64>(column).map(|number| number as u64)
}

/// Reads a message from four columns: actor, window id, message type and payload.
pub fn message(row: &Row, first_column: usize) -> rusqlite::Result<Message> {
    let actor: String = row.get(first_column)?;
    Ok(Message {
        actor: actor.into(),
        window_id: row.get(first_column + 1)?,
        msg_type: row.get(first_column + 2)?,
        payload: json(row, first_column + 3)?,
    })
}

pub fn timer(row: &Row) -> rusqlite::Result<Timer> {
    Ok(Timer { id: number(row, 0)?, due_ms: number(row, 1)?, message: message(row, 2)? })
}

pub fn llm_call(row: &Row) -> rusqlite::Result<LlmCall> {
    Ok(LlmCall {
        at_ms: number(row, 0)?,
        window_id: row.get(1)?,
        task_id: row.get(2)?,
        usage: Usage {
            tier: from_word(row, 3)?,
            provider: row.get(4)?,
            model: row.get(5)?,
            input_tokens: number(row, 6)?,
            cached_tokens: number(row, 7)?,
            cache_write_tokens: number(row, 8)?,
            output_tokens: number(row, 9)?,
            cost_usd: row.get(10)?,
            first_token_ms: row.get::<_, Option<i64>>(11)?.map(|ms| ms as u64),
            latency_ms: number(row, 12)?,
            status: from_word(row, 13)?,
        },
    })
}

pub fn journal_step(row: &Row) -> rusqlite::Result<JournalStep> {
    let finished = row.get_ref(3)?.data_type() != Type::Null;
    Ok(JournalStep {
        task_id: row.get(0)?,
        step: row.get(1)?,
        call: json(row, 2)?,
        result: if finished { Some(json(row, 3)?) } else { None },
    })
}

/// The name of a choice, such as `architect`, without the quotes of JSON.
pub fn word(choice: &impl Serialize) -> Result<String, OsError> {
    Ok(serde_json::to_value(choice)?.as_str().unwrap_or_default().into())
}

pub fn from_word<T: DeserializeOwned>(row: &Row, column: usize) -> rusqlite::Result<T> {
    serde_json::from_value(Value::String(row.get(column)?)).map_err(|error| {
        rusqlite::Error::FromSqlConversionFailure(column, Type::Text, Box::new(error))
    })
}

pub fn json<T: DeserializeOwned>(row: &Row, column: usize) -> rusqlite::Result<T> {
    let text = row.get_ref(column)?.as_str()?;
    serde_json::from_str(text).map_err(|error| {
        rusqlite::Error::FromSqlConversionFailure(column, Type::Text, Box::new(error))
    })
}
