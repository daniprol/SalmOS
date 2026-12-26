//! Whole letters as they came, compressed.

use std::io::{Read, Write};

use flate2::Compression;
use flate2::read::ZlibDecoder;
use flate2::write::ZlibEncoder;
use os_core::OsError;
use rusqlite::{Connection, params};

use super::{row, run};

/// More than any provider sends in one letter. A file that somebody damaged can't fill the memory.
const MOST_BYTES: u64 = 200 * 1024 * 1024;

pub fn put(db: &Connection, letter: i64, raw: &[u8]) -> Result<(), OsError> {
    let packed = pack(raw)?;
    run(db, "INSERT OR REPLACE INTO raws (letter, raw) VALUES (?1, ?2)", params![letter, packed])?;
    run(db, "UPDATE letters SET is_full = 1 WHERE id = ?1", [letter]).map(|_| ())
}

pub fn get(db: &Connection, letter: i64) -> Result<Option<Vec<u8>>, OsError> {
    let packed = row(db, "SELECT raw FROM raws WHERE letter = ?1", [letter], |row| {
        row.get::<_, Vec<u8>>(0)
    })?;
    packed.map(|packed| unpack(&packed)).transpose()
}

pub fn pack(raw: &[u8]) -> Result<Vec<u8>, OsError> {
    let mut packer = ZlibEncoder::new(Vec::new(), Compression::fast());
    packer.write_all(raw).and_then(|()| packer.finish()).map_err(failed)
}

pub fn unpack(packed: &[u8]) -> Result<Vec<u8>, OsError> {
    let mut raw = Vec::new();
    ZlibDecoder::new(packed).take(MOST_BYTES).read_to_end(&mut raw).map_err(failed)?;
    Ok(raw)
}

fn failed(error: std::io::Error) -> OsError {
    OsError::Store(error.to_string())
}
