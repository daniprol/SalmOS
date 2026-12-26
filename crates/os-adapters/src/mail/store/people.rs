//! The people in the letters, to find them by the start of a name or an address.

use os_core::OsError;
use os_core::mail::Person;
use rusqlite::{Connection, params};

use super::search::words_to_match;
use super::{integer, row, rows, run};

const MOST_FOUND: usize = 10;

/// Somebody got a letter from the person, or wrote one.
pub fn note(
    db: &Connection,
    account: &str,
    own: &[String],
    person: &Person,
    is_receiver: bool,
    at_ms: u64,
) -> Result<(), OsError> {
    let address = person.address.trim().to_lowercase();
    if !address.contains('@') || own.contains(&address) {
        return Ok(());
    }
    let sql = "SELECT id, name FROM people WHERE account = ?1 AND address = ?2";
    let known = row(db, sql, [account, address.as_str()], |row| {
        Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))
    })?;
    let (wrote, got) = (i64::from(is_receiver), i64::from(!is_receiver));
    let name = person.name.trim();
    let id = match &known {
        Some((id, before)) => {
            // Names in letters of the person are the ones that they gave.
            let name = if name.is_empty() { before } else { name };
            run(
                db,
                "UPDATE people SET name = ?2, wrote = wrote + ?3, got = got + ?4,
                    last_ms = MAX(last_ms, ?5) WHERE id = ?1",
                params![id, name, wrote, got, integer(at_ms)],
            )?;
            if name == before {
                return Ok(());
            }
            *id
        }
        None => {
            run(
                db,
                "INSERT INTO people (account, address, name, wrote, got, last_ms)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![account, address, name, wrote, got, integer(at_ms)],
            )?;
            db.last_insert_rowid()
        }
    };
    run(db, "DELETE FROM people_words WHERE rowid = ?1", [id])?;
    let sql = "INSERT INTO people_words (rowid, name, address) VALUES (?1, ?2, ?3)";
    run(db, sql, params![id, name, address]).map(|_| ())
}

/// Those that the person writes to come first.
pub fn find(db: &Connection, words: &str) -> Result<Vec<Person>, OsError> {
    let wanted = words_to_match(words);
    if wanted.is_empty() {
        return Ok(Vec::new());
    }
    let found = rows(
        db,
        "SELECT name, address FROM people
         WHERE id IN (SELECT rowid FROM people_words WHERE people_words MATCH ?1)
         GROUP BY address ORDER BY SUM(wrote) * 10 + SUM(got) DESC, MAX(last_ms) DESC LIMIT ?2",
        params![wanted.join(" AND "), MOST_FOUND as i64],
        |row| Ok(Person { name: row.get(0)?, address: row.get(1)? }),
    )?;
    Ok(found)
}
