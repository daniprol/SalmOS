//! The tables of the mail on this computer.

use os_core::OsError;
use rusqlite::{Connection, TransactionBehavior};

use super::store_error;

/// Goes up by one when an older SalmOS could no longer work with the file. It refuses the file then, so what only adds
/// something goes into `ADDED`.
const VERSION: i64 = 1;

const SCHEMA: &str = "
CREATE TABLE accounts (
    id         TEXT PRIMARY KEY,
    position   INTEGER NOT NULL,
    account    TEXT NOT NULL,              -- os_core::mail::MailAccount as JSON. No password
    is_loaded  INTEGER NOT NULL DEFAULT 0, -- all letters were here once
    has_labels INTEGER NOT NULL DEFAULT 0  -- like Gmail: one letter in several folders
);
CREATE TABLE folders (
    id        INTEGER PRIMARY KEY AUTOINCREMENT,
    account   TEXT NOT NULL REFERENCES accounts (id),
    path      TEXT NOT NULL,               -- the name as the server writes it
    name      TEXT NOT NULL,               -- for people
    role      TEXT,                        -- os_core::mail::FolderRole
    validity  INTEGER NOT NULL DEFAULT 0,  -- UIDVALIDITY
    next      INTEGER NOT NULL DEFAULT 0,  -- UIDNEXT
    changes   INTEGER NOT NULL DEFAULT 0,  -- HIGHESTMODSEQ
    status    TEXT NOT NULL DEFAULT '',    -- the numbers of the server when all was read
    is_loaded INTEGER NOT NULL DEFAULT 0,
    UNIQUE (account, path)
);
CREATE TABLE threads (
    id            INTEGER PRIMARY KEY AUTOINCREMENT,
    account       TEXT NOT NULL REFERENCES accounts (id),
    snoozed_ms    INTEGER,                 -- away from the inbox until then
    back_ms       INTEGER,                 -- when it came back, to be on top
    suggested     TEXT,                    -- os_core::mail::HintAction, or empty for nothing
    suggested_for INTEGER                  -- the letter that was the latest then
);
-- Conversations that became a part of another one, for windows that still show them.
CREATE TABLE joined (old INTEGER PRIMARY KEY, thread INTEGER NOT NULL);
CREATE TABLE letters (
    id           INTEGER PRIMARY KEY AUTOINCREMENT,
    account      TEXT NOT NULL REFERENCES accounts (id),
    key          TEXT NOT NULL,            -- Message-ID, or a hash when there is none
    mark         TEXT NOT NULL,            -- a hash of From, Date and Subject, see `letters/keys.rs`
    thread       INTEGER NOT NULL,
    at_ms        INTEGER NOT NULL,
    from_name    TEXT NOT NULL,
    from_address TEXT NOT NULL,
    receivers    TEXT NOT NULL,            -- To and Cc, as JSON
    subject      TEXT NOT NULL,
    topic        TEXT NOT NULL,            -- the subject without Re: and such
    start        TEXT NOT NULL DEFAULT '',
    size         INTEGER NOT NULL,
    is_own       INTEGER NOT NULL,         -- the person wrote it
    has_files    INTEGER NOT NULL DEFAULT 0,
    is_bulk      INTEGER NOT NULL DEFAULT 0,
    is_full      INTEGER NOT NULL DEFAULT 0, -- it is in `raws`
    unread       INTEGER NOT NULL,
    starred      INTEGER NOT NULL,
    answered     INTEGER NOT NULL,
    hint         TEXT,                     -- os_core::mail::MailHint
    reply        TEXT,                     -- what the person answered to an invitation
    seen_in      INTEGER NOT NULL DEFAULT 0, -- a bit for each kind of folder, see `shelves.rs`
    UNIQUE (account, key)
);
CREATE INDEX letters_by_thread ON letters (thread, at_ms);
CREATE INDEX letters_by_topic ON letters (account, topic, at_ms);
CREATE INDEX letters_without_text ON letters (account, at_ms) WHERE is_full = 0;
CREATE TABLE raws (letter INTEGER PRIMARY KEY, raw BLOB NOT NULL); -- compressed with zlib
-- Where a letter is on the server. `uid` is NULL until the server has told it.
CREATE TABLE places (
    id       INTEGER PRIMARY KEY,
    letter   INTEGER NOT NULL,
    folder   INTEGER NOT NULL,
    uid      INTEGER,
    flags    INTEGER NOT NULL,             -- as the server had them last
    since_ms INTEGER NOT NULL
);
CREATE UNIQUE INDEX places_by_uid ON places (folder, uid);
CREATE INDEX places_by_letter ON places (letter);
-- All ids of letters that a conversation has or names.
CREATE TABLE known_ids (
    account TEXT NOT NULL,
    id      TEXT NOT NULL,
    thread  INTEGER NOT NULL,
    PRIMARY KEY (account, id)
) WITHOUT ROWID;
CREATE INDEX known_ids_by_thread ON known_ids (thread);
-- Which conversations a list shows: `place` is a folder, or a number below 0, see `shelves.rs`.
CREATE TABLE shelves (
    place   INTEGER NOT NULL,
    thread  INTEGER NOT NULL,
    account TEXT NOT NULL,
    at_ms   INTEGER NOT NULL,
    unread  INTEGER NOT NULL,
    PRIMARY KEY (place, thread)
) WITHOUT ROWID;
CREATE INDEX shelves_by_thread ON shelves (thread);
CREATE INDEX shelves_by_time ON shelves (place, at_ms DESC, thread DESC);
CREATE INDEX shelves_by_account ON shelves (place, account, at_ms DESC, thread DESC);
CREATE INDEX shelves_unread ON shelves (place) WHERE unread = 1;
-- What the server has to do yet, in this order.
CREATE TABLE tasks (
    id         INTEGER PRIMARY KEY AUTOINCREMENT,
    account    TEXT NOT NULL REFERENCES accounts (id),
    change     INTEGER,                    -- the id in `changes`
    letter     INTEGER NOT NULL,
    kind       TEXT NOT NULL,              -- see `tasks.rs`
    folder     INTEGER NOT NULL,
    uid        INTEGER,
    target     INTEGER,                    -- the folder where it goes
    flags      TEXT NOT NULL DEFAULT '',
    tries      INTEGER NOT NULL DEFAULT 0,
    is_running INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX tasks_by_account ON tasks (account, id);
CREATE INDEX tasks_by_letter ON tasks (letter);
CREATE TABLE changes (
    id    INTEGER PRIMARY KEY AUTOINCREMENT,
    at_ms INTEGER NOT NULL,
    steps TEXT NOT NULL
);
CREATE TABLE drafts (
    id         INTEGER PRIMARY KEY AUTOINCREMENT,
    account    TEXT NOT NULL,
    draft      TEXT NOT NULL,              -- os_core::mail::Draft as JSON, without its files
    kind       TEXT NOT NULL,              -- letter, invite or unsubscribe
    state      TEXT NOT NULL,              -- draft, waiting or sending
    changed_ms INTEGER NOT NULL,
    at_ms      INTEGER NOT NULL DEFAULT 0, -- when it should leave
    next_ms    INTEGER NOT NULL DEFAULT 0, -- when it is tried next
    tries      INTEGER NOT NULL DEFAULT 0,
    turn       INTEGER NOT NULL DEFAULT 0, -- goes up whenever it is put into the outbox
    receivers  TEXT NOT NULL DEFAULT '',
    raw        BLOB
);
CREATE INDEX drafts_by_state ON drafts (state, next_ms);
CREATE TABLE draft_files (
    id    INTEGER PRIMARY KEY AUTOINCREMENT,
    draft INTEGER NOT NULL,
    name  TEXT NOT NULL,
    bytes BLOB NOT NULL
);
CREATE INDEX draft_files_by_draft ON draft_files (draft);
CREATE TABLE people (
    id      INTEGER PRIMARY KEY AUTOINCREMENT,
    account TEXT NOT NULL,
    address TEXT NOT NULL,
    name    TEXT NOT NULL,
    wrote   INTEGER NOT NULL,              -- letters of the person to them
    got     INTEGER NOT NULL,
    last_ms INTEGER NOT NULL,
    UNIQUE (account, address)
);
CREATE VIRTUAL TABLE words USING fts5 (
    sender, receivers, copies, subject, text,
    content = '', contentless_delete = 1,
    tokenize = 'unicode61 remove_diacritics 2', prefix = '2 3'
);
CREATE VIRTUAL TABLE people_words USING fts5 (
    name, address,
    content = '', contentless_delete = 1,
    tokenize = 'unicode61 remove_diacritics 2', prefix = '1 2'
);
";

/// What came after 0.7.0. Older versions don't look at it, so people can go back to them.
const ADDED: &str = "
CREATE TABLE IF NOT EXISTS reminders (
    letter  INTEGER PRIMARY KEY,           -- one that the person sent
    due_ms  INTEGER NOT NULL,              -- when it comes back if nobody has answered
    is_back INTEGER NOT NULL DEFAULT 0     -- it is in the inbox again
);
";

/// Creates the tables in a new file, and brings an older one up to date. Leaves a file from a newer SalmOS untouched.
pub fn create(db: &mut Connection) -> Result<(), OsError> {
    let transaction =
        db.transaction_with_behavior(TransactionBehavior::Immediate).map_err(store_error)?;
    let version: i64 = transaction
        .pragma_query_value(None, "user_version", |row| row.get(0))
        .map_err(store_error)?;
    match version {
        0 => {
            transaction.execute_batch(SCHEMA).map_err(store_error)?;
            transaction.pragma_update(None, "user_version", VERSION).map_err(store_error)?;
        }
        VERSION => {}
        _ => {
            return Err(OsError::Store(format!(
                "the mail was made by a newer SalmOS (its schema is {version}, and this version \
                 understands {VERSION}). Please update SalmOS"
            )));
        }
    }
    transaction.execute_batch(ADDED).map_err(store_error)?;
    transaction.commit().map_err(store_error)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn older_versions_and_this_one_can_share_the_file() {
        let mut db = Connection::open_in_memory().unwrap();
        db.execute_batch(SCHEMA).unwrap();
        let account = "INSERT INTO accounts (id, position, account) VALUES ('me', 0, '{}')";
        db.execute(account, []).unwrap();
        db.pragma_update(None, "user_version", 1).unwrap();
        for _ in 0..2 {
            create(&mut db).unwrap();
            let count = |table: &str| -> i64 {
                let sql = format!("SELECT COUNT(*) FROM {table}");
                db.query_row(&sql, [], |row| row.get(0)).unwrap()
            };
            assert_eq!((count("accounts"), count("reminders")), (1, 0));
            let version = db.pragma_query_value(None, "user_version", |row| row.get::<_, i64>(0));
            assert_eq!(version.unwrap(), 1, "0.7.0 refuses every other number");
        }
        db.pragma_update(None, "user_version", VERSION + 1).unwrap();
        assert!(create(&mut db).unwrap_err().to_string().contains("newer SalmOS"));
    }
}
