//! The parts of an Office file, which is a zip archive. Parts that nobody changed are copied as they are,
//! still compressed.

use std::collections::{BTreeMap, HashMap};
use std::io::{Cursor, Read, Write};

use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

use crate::{Unreadable, broken};

/// Larger parts are refused. A small archive can hold a part that would fill all memory.
pub const MAX_PART: u64 = 256 * 1024 * 1024;
const MAX_ALL_PARTS: u64 = 1024 * 1024 * 1024;
const MAX_PARTS: usize = 20_000;

pub struct Package<'a> {
    archive: ZipArchive<Cursor<&'a [u8]>>,
    /// Where each part is. The names are as [`plain`] makes them.
    index: HashMap<String, usize>,
    /// The parts that are different now, by plain name. `None` for those that are gone.
    changed: BTreeMap<String, Option<Vec<u8>>>,
    /// The names of new parts as they were given, by plain name.
    new_names: BTreeMap<String, String>,
}

impl<'a> Package<'a> {
    pub fn open(bytes: &'a [u8]) -> Result<Self, Unreadable> {
        let mut archive =
            ZipArchive::new(Cursor::new(bytes)).map_err(|error| no_archive(bytes, error))?;
        if archive.len() > MAX_PARTS {
            return Err(Unreadable::TooLarge);
        }
        let mut index = HashMap::new();
        for number in 0..archive.len() {
            let entry = archive.by_index_raw(number).map_err(broken)?;
            if entry.encrypted() {
                return Err(Unreadable::Password);
            }
            let name = entry.name().map_err(broken)?;
            // With two parts of one name, each program could read another one.
            if index.insert(plain(&name), number).is_some() {
                return Err(broken("two parts have the same name"));
            }
        }
        let mut package =
            Self { archive, index, changed: BTreeMap::new(), new_names: BTreeMap::new() };
        package.check_sizes()?;
        Ok(package)
    }

    /// Unpacks everything once, because an archive can lie about the sizes.
    fn check_sizes(&mut self) -> Result<(), Unreadable> {
        let mut rest = MAX_ALL_PARTS;
        for number in 0..self.archive.len() {
            let entry = self.archive.by_index(number).map_err(damaged)?;
            let size = std::io::copy(&mut entry.take(MAX_PART + 1), &mut std::io::sink());
            let size = size.map_err(damaged)?;
            rest = rest.checked_sub(size).ok_or(Unreadable::TooLarge)?;
            if size > MAX_PART {
                return Err(Unreadable::TooLarge);
            }
        }
        Ok(())
    }

    /// The plain names of all parts.
    pub fn names(&self) -> Vec<String> {
        let added = self.changed.iter().filter(|(_, part)| part.is_some()).map(|(name, _)| name);
        let kept = self.index.keys().filter(|name| !self.changed.contains_key(*name));
        let mut names: Vec<String> = added.chain(kept).cloned().collect();
        names.sort();
        names
    }

    pub fn has(&self, name: &str) -> bool {
        let name = plain(name);
        match self.changed.get(&name) {
            Some(part) => part.is_some(),
            None => self.index.contains_key(&name),
        }
    }

    pub fn read(&mut self, name: &str) -> Result<String, Unreadable> {
        let name = plain(name);
        let missing = || broken(format!("`{name}` is missing"));
        let mut bytes = match self.changed.get(&name) {
            Some(part) => part.clone().ok_or_else(missing)?,
            None => self.read_bytes(&name)?,
        };
        if bytes.starts_with(b"\xef\xbb\xbf") {
            bytes.drain(..3);
        }
        String::from_utf8(bytes).map_err(|_| broken(format!("`{name}` is not in UTF-8")))
    }

    /// A part that is no text, as it was in the file.
    pub fn read_bytes(&mut self, name: &str) -> Result<Vec<u8>, Unreadable> {
        let name = plain(name);
        let number =
            *self.index.get(&name).ok_or_else(|| broken(format!("`{name}` is missing")))?;
        let mut bytes = Vec::new();
        self.archive.by_index(number).map_err(broken)?.read_to_end(&mut bytes).map_err(broken)?;
        Ok(bytes)
    }

    /// Puts a part into the file, or another one in its place. It can be a text or not.
    pub fn write(&mut self, name: &str, part: impl Into<Vec<u8>>) -> Result<(), Unreadable> {
        let part = part.into();
        if part.len() as u64 > MAX_PART {
            return Err(Unreadable::TooLarge);
        }
        let known = plain(name);
        if !self.index.contains_key(&known) {
            let name = name.trim_start_matches('/');
            self.new_names.entry(known.clone()).or_insert_with(|| name.into());
        }
        self.changed.insert(known, Some(part));
        Ok(())
    }

    pub fn remove(&mut self, name: &str) {
        self.changed.insert(plain(name), None);
    }

    /// The new archive, with the parts in their old order.
    pub fn finish(&mut self) -> Result<Vec<u8>, Unreadable> {
        let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
        // Without a date, the same steps always give the same file.
        let options = SimpleFileOptions::default()
            .compression_method(CompressionMethod::Deflated)
            .last_modified_time(zip::DateTime::default());
        for number in 0..self.archive.len() {
            let entry = self.archive.by_index_raw(number).map_err(broken)?;
            let name = entry.name().map_err(broken)?.into_owned();
            match self.changed.get(&plain(&name)) {
                None => writer.raw_copy_file(entry).map_err(broken)?,
                Some(None) => {}
                Some(Some(part)) => {
                    writer.start_file(name, options).map_err(broken)?;
                    writer.write_all(part).map_err(broken)?;
                }
            }
        }
        for (name, part) in &self.changed {
            if let (Some(part), false) = (part, self.index.contains_key(name)) {
                let name = self.new_names.get(name).unwrap_or(name);
                writer.start_file(name.as_str(), options).map_err(broken)?;
                writer.write_all(part).map_err(broken)?;
            }
        }
        Ok(writer.finish().map_err(broken)?.into_inner())
    }
}

fn damaged(error: impl ToString) -> Unreadable {
    Unreadable::Damaged(error.to_string())
}

/// What a file is that is no archive. One with a password is a file in the old format, with the real one in it.
fn no_archive(bytes: &[u8], error: impl ToString) -> Unreadable {
    let has = |name: &str| {
        let name: Vec<u8> = name.encode_utf16().flat_map(u16::to_le_bytes).collect();
        bytes.windows(name.len()).any(|part| part == name)
    };
    if bytes.starts_with(b"PK") {
        return damaged(error);
    }
    if !bytes.starts_with(&[0xd0, 0xcf, 0x11, 0xe0]) {
        return broken(error);
    }
    if has("EncryptedPackage") { Unreadable::Password } else { Unreadable::Old }
}

/// A new file with these parts, by name. The same parts always give the same file.
pub fn archive(parts: &[(&str, String)]) -> Result<Vec<u8>, Unreadable> {
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default().last_modified_time(zip::DateTime::default());
    for (name, part) in parts {
        writer.start_file(*name, options).map_err(broken)?;
        writer.write_all(part.as_bytes()).map_err(broken)?;
    }
    Ok(writer.finish().map_err(broken)?.into_inner())
}

/// The name of a part as it is compared: some programs write `/xl\Workbook.xml` for `xl/workbook.xml`.
pub fn plain(name: &str) -> String {
    name.replace('\\', "/").trim_start_matches('/').to_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_that_does_not_open_says_what_it_is() {
        let why = |bytes: &[u8]| Package::open(bytes).err().unwrap();
        let old = |name: &str| {
            let mut bytes = vec![0xd0, 0xcf, 0x11, 0xe0, 0, 0, 0];
            bytes.extend(name.encode_utf16().flat_map(u16::to_le_bytes));
            bytes
        };
        assert_eq!(why(&old("EncryptedPackage")), Unreadable::Password);
        assert_eq!(why(&old("WordDocument")), Unreadable::Old);
        assert!(matches!(why(b"a text"), Unreadable::Broken(_)));
        let whole = archive(&[("a.xml", "<a/>".repeat(99))]).unwrap();
        assert!(Package::open(&whole).is_ok());
        assert!(matches!(why(&whole[..whole.len() / 2]), Unreadable::Damaged(_)));
    }

    #[test]
    fn a_new_part_has_its_name_as_it_was_given() {
        let old = archive(&[("a.xml", "<a/>".into())]).unwrap();
        let mut package = Package::open(&old).unwrap();
        package.write("word/newPart.xml", "<b/>").unwrap();
        package.write("word/newpart.xml", "<c/>").unwrap();
        let file = package.finish().unwrap();
        // Some programs find a part only by the very name that others call it.
        let archive = ZipArchive::new(Cursor::new(&*file)).unwrap();
        assert!(archive.index_for_name("word/newPart.xml").is_some());
        assert_eq!(Package::open(&file).unwrap().read("word/newPart.xml").unwrap(), "<c/>");
    }
}
