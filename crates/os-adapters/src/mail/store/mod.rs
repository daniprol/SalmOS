//! The mail on this computer, in one SQLite file. The screens only ever read this file, and everything that
//! the person does changes it at once.
//!
//! - [`accounts`]: accounts and their folders.
//! - [`letters`]: adds letters and what is known about them, and [`threads`] puts them into conversations.
//! - [`shelves`]: which list shows a conversation, prepared, so that long lists are fast.
//! - [`lists`]: the rows of a list, and [`search`] what the person searches for.
//! - [`changes`]: what the person does with conversations, and [`undo`] takes it back.
//! - [`marks`]: flags and folders of a single letter.
//! - [`tasks`]: what the server has to do yet because of that.
//! - [`drafts`]: letters that the person writes, and [`parcels`] those in the outbox.
//! - [`people`]: whom the person writes to.

pub mod accounts;
pub mod changes;
pub mod drafts;
pub mod letters;
pub mod lists;
pub mod marks;
pub mod parcels;
pub mod people;
pub mod raws;
mod schema;
pub mod search;
pub mod shelves;
pub mod tasks;
pub mod threads;
pub mod undo;

use std::fs::OpenOptions;
use std::path::Path;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use os_core::OsError;
use rusqlite::{Connection, OptionalExtension, Params, Row, TransactionBehavior};

/// Two connections, so that a list never waits for letters that are being stored.
pub struct Store {
    reader: Mutex<Connection>,
    writer: Mutex<Connection>,
}

impl Store {
    pub fn open(path: &Path) -> Result<Self, OsError> {
        let failed = |error: std::io::Error| OsError::Store(format!("{}: {error}", path.display()));
        if let Some(folder) = path.parent() {
            std::fs::create_dir_all(folder).map_err(failed)?;
        }
        // SQLite gives its other files the permissions of this one.
        let mut options = OpenOptions::new();
        options.append(true).create(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        let file = options.open(path).map_err(failed)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            file.set_permissions(std::fs::Permissions::from_mode(0o600)).map_err(failed)?;
        }
        drop(file);
        let mut writer = connect(path)?;
        schema::create(&mut writer)?;
        Ok(Store { reader: Mutex::new(connect(path)?), writer: Mutex::new(writer) })
    }

    /// Reads. Never waits for a change that is being written.
    pub fn read<T>(
        &self,
        read: impl FnOnce(&Connection) -> Result<T, OsError>,
    ) -> Result<T, OsError> {
        read(&lock(&self.reader))
    }

    /// Changes something, all of it or nothing.
    pub fn write<T>(
        &self,
        write: impl FnOnce(&Connection) -> Result<T, OsError>,
    ) -> Result<T, OsError> {
        let mut db = lock(&self.writer);
        let transaction =
            db.transaction_with_behavior(TransactionBehavior::Immediate).map_err(store_error)?;
        let result = write(&transaction)?;
        transaction.commit().map_err(store_error)?;
        Ok(result)
    }

    /// Makes the file smaller after a lot is gone, so that nothing of it is left on the disk.
    pub fn shrink(&self) -> Result<(), OsError> {
        let db = lock(&self.writer);
        db.execute_batch("VACUUM; PRAGMA wal_checkpoint(TRUNCATE);").map_err(store_error)
    }
}

fn connect(path: &Path) -> Result<Connection, OsError> {
    let db = Connection::open(path)
        .map_err(|error| OsError::Store(format!("{}: {error}", path.display())))?;
    db.busy_timeout(Duration::from_secs(10)).map_err(store_error)?;
    db.set_prepared_statement_cache_capacity(100);
    // Nothing is lost after a power cut. A letter that is on its way must not leave a second time.
    db.execute_batch(
        "PRAGMA journal_mode = WAL; PRAGMA synchronous = FULL; PRAGMA foreign_keys = ON;
         PRAGMA cache_size = -16000; PRAGMA temp_store = MEMORY;",
    )
    .map_err(store_error)?;
    Ok(db)
}

fn lock(db: &Mutex<Connection>) -> MutexGuard<'_, Connection> {
    db.lock().unwrap_or_else(PoisonError::into_inner)
}

pub fn store_error(error: rusqlite::Error) -> OsError {
    OsError::Store(error.to_string())
}

/// Runs a query and turns each row into a `T`.
pub fn rows<T>(
    db: &Connection,
    sql: &str,
    params: impl Params,
    read: impl FnMut(&Row) -> rusqlite::Result<T>,
) -> Result<Vec<T>, OsError> {
    let mut statement = db.prepare_cached(sql).map_err(store_error)?;
    let rows = statement.query_map(params, read).map_err(store_error)?;
    rows.collect::<rusqlite::Result<_>>().map_err(store_error)
}

/// The first row, if there is one.
pub fn row<T>(
    db: &Connection,
    sql: &str,
    params: impl Params,
    read: impl FnOnce(&Row) -> rusqlite::Result<T>,
) -> Result<Option<T>, OsError> {
    let mut statement = db.prepare_cached(sql).map_err(store_error)?;
    statement.query_row(params, read).optional().map_err(store_error)
}

/// Runs a statement without rows. Returns how many rows it changed.
pub fn run(db: &Connection, sql: &str, params: impl Params) -> Result<usize, OsError> {
    let mut statement = db.prepare_cached(sql).map_err(store_error)?;
    statement.execute(params).map_err(store_error)
}

/// SQLite integers are signed. A time too large for them means "never", and stays so.
pub fn integer(number: u64) -> i64 {
    i64::try_from(number).unwrap_or(i64::MAX)
}

pub fn unsigned(row: &Row, column: usize) -> rusqlite::Result<u64> {
    row.get::<_, i64>(column).map(|number| u64::try_from(number).unwrap_or(0))
}

/// A word such as `inbox` for a value without fields.
pub fn word(value: impl serde::Serialize) -> String {
    match serde_json::to_value(value) {
        Ok(serde_json::Value::String(word)) => word,
        _ => String::new(),
    }
}

pub fn from_word<T: serde::de::DeserializeOwned>(word: &str) -> Option<T> {
    serde_json::from_value(serde_json::Value::String(word.into())).ok()
}
