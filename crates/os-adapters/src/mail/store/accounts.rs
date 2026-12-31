//! The accounts and their folders.

use std::collections::BTreeSet;

use os_core::mail::{FolderRole, MailAccount, MailFolder};
use os_core::{OsError, tr_with};
use rusqlite::{Connection, Row, params};

use super::{from_word, row, rows, run, shelves, unsigned, word};

/// A folder of the server.
#[derive(Debug, Clone, PartialEq)]
pub struct Folder {
    pub id: i64,
    pub path: String,
    pub role: Option<FolderRole>,
    pub validity: u32,
    pub next: u32,
    pub changes: u64,
    pub status: String,
    pub is_loaded: bool,
}

/// A folder that the server has now.
#[derive(Debug, Clone, PartialEq)]
pub struct NewFolder {
    pub path: String,
    pub name: String,
    pub role: Option<FolderRole>,
}

/// The status of a folder that the server doesn't have yet.
pub const MADE_HERE: &str = "new";

const FOLDER: &str =
    "SELECT id, path, role, validity, next, changes, status, is_loaded FROM folders";

pub fn all(db: &Connection) -> Result<Vec<MailAccount>, OsError> {
    let texts = rows(db, "SELECT account FROM accounts ORDER BY position", [], |row| {
        row.get::<_, String>(0)
    });
    texts?.iter().map(|text| Ok(serde_json::from_str(text)?)).collect()
}

pub fn find(db: &Connection, id: &str) -> Result<Option<MailAccount>, OsError> {
    let text =
        row(db, "SELECT account FROM accounts WHERE id = ?1", [id], |row| row.get::<_, String>(0))?;
    text.map(|text| Ok(serde_json::from_str(&text)?)).transpose()
}

pub fn get(db: &Connection, id: &str) -> Result<MailAccount, OsError> {
    find(db, id)?.ok_or_else(|| {
        OsError::Invalid(tr_with("there is no account `{account}`", &[("account", &id)]))
    })
}

pub fn put(db: &Connection, account: &MailAccount) -> Result<(), OsError> {
    run(
        db,
        "INSERT INTO accounts (id, position, account)
         VALUES (?1, (SELECT COALESCE(MAX(position), 0) + 1 FROM accounts), ?2)
         ON CONFLICT (id) DO UPDATE SET account = excluded.account",
        params![account.id, serde_json::to_string(account)?],
    )
    .map(|_| ())
}

/// All addresses of the person, in small letters.
pub fn own_addresses(db: &Connection) -> Result<Vec<String>, OsError> {
    Ok(all(db)?.iter().map(|account| account.address.to_lowercase()).collect())
}

/// Forgets the account and everything that is here because of it.
pub fn remove(db: &Connection, id: &str) -> Result<(), OsError> {
    for sql in [
        "DELETE FROM shelves WHERE thread IN (SELECT id FROM threads WHERE account = ?1)",
        "DELETE FROM joined WHERE thread IN (SELECT id FROM threads WHERE account = ?1)",
        "DELETE FROM words WHERE rowid IN (SELECT id FROM letters WHERE account = ?1)",
        "DELETE FROM raws WHERE letter IN (SELECT id FROM letters WHERE account = ?1)",
        "DELETE FROM places WHERE letter IN (SELECT id FROM letters WHERE account = ?1)",
        "DELETE FROM reminders WHERE letter IN (SELECT id FROM letters WHERE account = ?1)",
        "DELETE FROM changes WHERE id IN (SELECT change FROM tasks WHERE account = ?1)",
        "DELETE FROM tasks WHERE account = ?1",
        "DELETE FROM known_ids WHERE account = ?1",
        "DELETE FROM letters WHERE account = ?1",
        "DELETE FROM threads WHERE account = ?1",
        "DELETE FROM draft_files WHERE draft IN (SELECT id FROM drafts WHERE account = ?1)",
        "DELETE FROM drafts WHERE account = ?1",
        "DELETE FROM people_words WHERE rowid IN (SELECT id FROM people WHERE account = ?1)",
        "DELETE FROM people WHERE account = ?1",
        "DELETE FROM folders WHERE account = ?1",
        "DELETE FROM accounts WHERE id = ?1",
    ] {
        run(db, sql, [id])?;
    }
    Ok(())
}

pub fn folders(db: &Connection, account: &str) -> Result<Vec<Folder>, OsError> {
    rows(db, &format!("{FOLDER} WHERE account = ?1 ORDER BY id"), [account], read_folder)
}

pub fn folder(db: &Connection, id: i64) -> Result<Option<Folder>, OsError> {
    row(db, &format!("{FOLDER} WHERE id = ?1"), [id], read_folder)
}

pub fn with_role(
    db: &Connection,
    account: &str,
    role: FolderRole,
) -> Result<Option<Folder>, OsError> {
    let sql = format!("{FOLDER} WHERE account = ?1 AND role = ?2 LIMIT 1");
    row(db, &sql, params![account, word(role)], read_folder)
}

fn read_folder(row: &Row) -> rusqlite::Result<Folder> {
    Ok(Folder {
        id: row.get(0)?,
        path: row.get(1)?,
        role: row.get::<_, Option<String>>(2)?.and_then(|role| from_word(&role)),
        validity: row.get(3)?,
        next: row.get(4)?,
        changes: unsigned(row, 5)?,
        status: row.get(6)?,
        is_loaded: row.get(7)?,
    })
}

/// The folders for the screen, with how many conversations have something unread. Drafts of other
/// programs are not here, so their folder is not either.
pub fn folders_to_show(db: &Connection, account: &str) -> Result<Vec<MailFolder>, OsError> {
    let mut found = rows(
        db,
        "SELECT id, name, role,
            (SELECT COUNT(*) FROM shelves WHERE place = folders.id AND unread = 1)
         FROM folders WHERE account = ?1 AND role IS NOT 'drafts' ORDER BY name COLLATE NOCASE",
        [account],
        |row| {
            Ok(MailFolder {
                id: row.get(0)?,
                name: row.get(1)?,
                role: row.get::<_, Option<String>>(2)?.and_then(|role| from_word(&role)),
                unread: unsigned(row, 3)? as usize,
            })
        },
    )?;
    found.sort_by_key(|folder| (folder.role.is_none(), folder.role));
    Ok(found)
}

/// Brings the folders here up to date. Returns whether something is not the same. One that was made here
/// waits until the server has it, unless the server has another one for the same.
pub fn set_folders(db: &Connection, account: &str, now: &[NewFolder]) -> Result<bool, OsError> {
    let mut has_changed = false;
    let mut replaced = Vec::new();
    for known in folders(db, account)? {
        if !now.iter().any(|folder| folder.path == known.path) {
            if known.status == MADE_HERE {
                if now.iter().any(|folder| folder.role.is_some() && folder.role == known.role) {
                    // The new one has the role alone.
                    run(db, "UPDATE folders SET role = NULL WHERE id = ?1", [known.id])?;
                    replaced.push(known);
                }
                continue;
            }
            let threads = threads_in(db, known.id)?;
            run(db, "DELETE FROM places WHERE folder = ?1", [known.id])?;
            run(db, "DELETE FROM tasks WHERE folder = ?1 OR target = ?1", [known.id])?;
            run(db, "DELETE FROM folders WHERE id = ?1", [known.id])?;
            shelves::refresh_all(db, &threads)?;
            has_changed = true;
        }
    }
    for folder in now {
        let changed = run(
            db,
            "INSERT INTO folders (account, path, name, role) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT (account, path) DO UPDATE SET name = excluded.name, role = excluded.role
             WHERE name IS NOT excluded.name OR role IS NOT excluded.role",
            params![account, folder.path, folder.name, folder.role.map(word)],
        )?;
        has_changed |= changed > 0;
    }
    for old in replaced {
        let role = old.role.map(word);
        let sql = "SELECT id FROM folders WHERE account = ?1 AND role = ?2";
        let new = row(db, sql, params![account, role], |row| row.get::<_, i64>(0))?;
        for sql in [
            "UPDATE places SET folder = ?2 WHERE folder = ?1",
            "UPDATE tasks SET folder = ?2 WHERE folder = ?1",
            "UPDATE tasks SET target = ?2 WHERE target = ?1",
        ] {
            run(db, sql, params![old.id, new])?;
        }
        run(db, "DELETE FROM folders WHERE id = ?1", [old.id])?;
        has_changed = true;
        shelves::refresh_all(db, &threads_in(db, new.unwrap_or_default())?)?;
    }
    let has_labels = now.iter().any(|folder| folder.role == Some(FolderRole::All));
    run(db, "UPDATE accounts SET has_labels = ?2 WHERE id = ?1", params![account, has_labels])?;
    Ok(has_changed)
}

fn threads_in(db: &Connection, folder: i64) -> Result<BTreeSet<i64>, OsError> {
    let sql = "SELECT DISTINCT l.thread FROM places p JOIN letters l ON l.id = p.letter
         WHERE p.folder = ?1";
    Ok(rows(db, sql, [folder], |row| row.get(0))?.into_iter().collect())
}

/// The account has another server now, so its numbers mean nothing anymore. The letters stay.
pub fn forget_uids(db: &Connection, account: &str) -> Result<(), OsError> {
    folders(db, account)?.iter().try_for_each(|folder| forget_folder_uids(db, folder.id))
}

/// The server has numbered the folder anew. The letters are the same, and find their places again by
/// their ids.
fn forget_folder_uids(db: &Connection, folder: i64) -> Result<(), OsError> {
    run(db, "UPDATE places SET uid = NULL, since_ms = 0 WHERE folder = ?1", [folder])?;
    run(db, "UPDATE tasks SET uid = NULL WHERE folder = ?1", [folder])?;
    let sql = "UPDATE folders SET validity = 0, next = 0, changes = 0, status = '' WHERE id = ?1";
    run(db, sql, [folder]).map(|_| ())
}

/// Notes how the server numbers a folder now. All that is known by older numbers has to be found again.
/// Returns whether there was something like that.
pub fn note_validity(db: &Connection, folder: i64, validity: u32) -> Result<bool, OsError> {
    let sql = "SELECT validity FROM folders WHERE id = ?1";
    let before = row(db, sql, [folder], |row| row.get::<_, u32>(0))?.unwrap_or(validity);
    if before == validity {
        return Ok(false);
    }
    if before != 0 {
        forget_folder_uids(db, folder)?;
    }
    run(db, "UPDATE folders SET validity = ?2 WHERE id = ?1", params![folder, validity])?;
    Ok(before != 0)
}

/// Whether a letter can be in several folders at once, as with Gmail, where a folder is a label.
pub fn has_labels(db: &Connection, account: &str) -> Result<bool, OsError> {
    let sql = "SELECT has_labels FROM accounts WHERE id = ?1";
    Ok(row(db, sql, [account], |row| row.get(0))?.unwrap_or(false))
}

pub fn is_loaded(db: &Connection, account: &str) -> Result<bool, OsError> {
    let sql = "SELECT is_loaded FROM accounts WHERE id = ?1";
    Ok(row(db, sql, [account], |row| row.get(0))?.unwrap_or(false))
}

pub fn set_loaded(db: &Connection, account: &str) -> Result<(), OsError> {
    run(db, "UPDATE accounts SET is_loaded = 1 WHERE id = ?1", [account]).map(|_| ())
}
