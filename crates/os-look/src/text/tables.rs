//! Reads which letters a font file has, without the rest of it: some have more than 100 megabytes.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;
use std::sync::Arc;

use harfrust::Tag;
use harfrust::font::{Blob, TableFunction};

/// The table with the letters.
const LETTERS: &[u8; 4] = b"cmap";
/// A bigger table of letters than this is damaged.
const MOST_BYTES: u32 = 16 << 20;

/// A font that knows its letters and nothing else. Of a collection it is the first font.
pub fn letters(path: &Path) -> Option<harfrust::Font> {
    let mut file = File::open(path).ok()?;
    let mut start = 0;
    let mut head = read(&mut file, start, 16)?;
    if head.starts_with(b"ttcf") {
        start = number(&head, 12)?;
        head = read(&mut file, start, 12)?;
    }
    let count = u16::from_be_bytes([*head.get(4)?, *head.get(5)?]);
    let tables = read(&mut file, start.checked_add(12)?, u32::from(count) * 16)?;
    let table = tables.as_chunks::<16>().0.iter().find(|table| table.starts_with(LETTERS))?;
    let (at, len) = (number(table, 8)?, number(table, 12)?);
    let bytes = Blob::from(read(&mut file, at, len.min(MOST_BYTES))?);
    let give = move |tag: Tag| (tag == Tag::new(LETTERS)).then(|| bytes.clone());
    harfrust::Font::new(TableFunction::new(Arc::new(give)), 0)
}

fn read(file: &mut File, at: u32, len: u32) -> Option<Vec<u8>> {
    let mut bytes = Vec::new();
    file.seek(SeekFrom::Start(at.into())).ok()?;
    file.take(len.into()).read_to_end(&mut bytes).ok()?;
    Some(bytes)
}

fn number(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}
