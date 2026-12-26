//! Letters on the server: reading them, their flags, and moving them. All of them are known by their UID in
//! the open folder.

use super::parse::{Value, after};
use super::{Code, Imap, Part};
use crate::mail::dates::{read_imap_time, write_imap_time};
use crate::mail::trouble::Trouble;

/// More letters than this never have the same id.
const MOST_WITH_ID: usize = 100;

/// The flags that matter here, as bits.
pub mod flag {
    pub const READ: u8 = 1;
    pub const STAR: u8 = 2;
    pub const ANSWERED: u8 = 4;
    pub const DRAFT: u8 = 8;
    /// Somebody deleted it, but the server keeps it until a program clears the folder.
    pub const DELETED: u8 = 16;

    const NAMES: [(&str, u8); 5] = [
        ("\\Seen", READ),
        ("\\Flagged", STAR),
        ("\\Answered", ANSWERED),
        ("\\Draft", DRAFT),
        ("\\Deleted", DELETED),
    ];

    pub fn read(names: &[super::Value]) -> u8 {
        let known = |name: &super::Value| NAMES.iter().find(|(known, _)| name.is(known));
        names.iter().filter_map(known).fold(0, |all, (_, bit)| all | bit)
    }
}

/// What came of a letter. `bytes` are its head or all of it, whatever was asked for.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Fetched {
    pub uid: u32,
    pub flags: u8,
    /// When it came to this server.
    pub at_ms: u64,
    pub size: u64,
    pub bytes: Vec<u8>,
}

/// Where letters are after a command, if the server tells it.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Moved {
    /// The [`super::folders::Selected::validity`] of the new UIDs.
    pub validity: u32,
    /// The old and the new UIDs.
    pub uids: Vec<(u32, u32)>,
}

impl Imap {
    /// The UIDs of all letters in the open folder that nobody has marked as deleted.
    pub fn uids(&mut self) -> Result<Vec<u32>, Trouble> {
        self.search(&[Part::Word("UNDELETED")])
    }

    /// The heads of letters that may have this id, which is without brackets. Servers look for a part of
    /// the line, so the caller has to compare it.
    pub fn with_id(&mut self, message_id: &str) -> Result<Vec<Fetched>, Trouble> {
        let words = Part::Word("UNDELETED HEADER MESSAGE-ID");
        let mut uids = self.search(&[words, Part::Text(&format!("<{message_id}>"))])?;
        if uids.is_empty() {
            // Some programs forget the brackets.
            uids = self.search(&[words, Part::Text(message_id)])?;
        }
        uids.reverse();
        uids.truncate(MOST_WITH_ID);
        self.heads(&uids)
    }

    fn search(&mut self, wanted: &[Part]) -> Result<Vec<u32>, Trouble> {
        let mut uids = Vec::new();
        let mut parts = vec![Part::Word("UID SEARCH")];
        parts.extend(wanted);
        self.ask(&parts, &mut |values| {
            if values.first().is_some_and(|name| name.is("SEARCH")) {
                let numbers = values.iter().skip(1).filter_map(Value::number);
                uids.extend(numbers.filter_map(|uid| u32::try_from(uid).ok()));
            }
        })?;
        uids.sort_unstable();
        uids.dedup();
        Ok(uids)
    }

    /// The head of letters, with all that a list shows but the start of the text.
    pub fn heads(&mut self, uids: &[u32]) -> Result<Vec<Fetched>, Trouble> {
        self.fetch(uids, "BODY[HEADER]", "BODY.PEEK[HEADER]")
    }

    /// Whole letters. Reading them does not mark them as read.
    pub fn whole(&mut self, uids: &[u32]) -> Result<Vec<Fetched>, Trouble> {
        self.fetch(uids, "BODY[]", "BODY.PEEK[]")
    }

    fn fetch(&mut self, uids: &[u32], name: &str, wanted: &str) -> Result<Vec<Fetched>, Trouble> {
        if uids.is_empty() {
            return Ok(Vec::new());
        }
        let mut found = Vec::new();
        let wanted = format!("(UID FLAGS INTERNALDATE RFC822.SIZE {wanted})");
        let parts = [Part::Word("UID FETCH"), Part::Word(&write_uids(uids)), Part::Word(&wanted)];
        self.ask(&parts, &mut |values| {
            let Some(parts) = letter(&values) else { return };
            let number = |name: &str| after(parts, name).and_then(Value::number);
            // Without the bytes it only says that some flags changed.
            let (Some(uid), Some(Value::Bytes(bytes))) = (number("UID"), after(parts, name)) else {
                return;
            };
            found.push(Fetched {
                uid: uid as u32,
                flags: after(parts, "FLAGS").map_or(0, |flags| flag::read(flags.list())),
                at_ms: after(parts, "INTERNALDATE")
                    .and_then(|time| read_imap_time(&time.text()))
                    .unwrap_or(0),
                size: number("RFC822.SIZE").unwrap_or(bytes.len() as u64),
                bytes: bytes.clone(),
            });
        })?;
        Ok(found)
    }

    /// The flags of all letters from this UID on, or only of those that changed since then.
    pub fn flags(&mut self, from: u32, since: Option<u64>) -> Result<Vec<(u32, u8)>, Trouble> {
        let since = since.map(|changes| format!("(CHANGEDSINCE {changes})"));
        let range = format!("{}:*", from.max(1));
        let mut parts =
            vec![Part::Word("UID FETCH"), Part::Word(&range), Part::Word("(UID FLAGS)")];
        parts.extend(since.as_deref().map(Part::Word));
        let mut found = Vec::new();
        self.ask(&parts, &mut |values| {
            let Some(parts) = letter(&values) else { return };
            let uid = after(parts, "UID").and_then(Value::number);
            if let (Some(uid), Some(flags)) = (uid, after(parts, "FLAGS")) {
                found.push((uid as u32, flag::read(flags.list())));
            }
        })?;
        Ok(found)
    }

    /// Sets or takes away flags such as `\Seen`.
    pub fn mark(&mut self, uids: &[u32], flags: &str, set: bool) -> Result<(), Trouble> {
        let what = if set { "+FLAGS.SILENT" } else { "-FLAGS.SILENT" };
        let flags = format!("({flags})");
        self.for_uids("UID STORE", uids, &[Part::Word(what), Part::Word(&flags)]).map(|_| ())
    }

    /// Moves letters to another folder.
    pub fn move_to(&mut self, uids: &[u32], path: &str) -> Result<Moved, Trouble> {
        if self.can("MOVE") {
            return self.with_new_uids("UID MOVE", uids, path);
        }
        let moved = self.copy_to(uids, path)?;
        self.delete(uids)?;
        Ok(moved)
    }

    pub fn copy_to(&mut self, uids: &[u32], path: &str) -> Result<Moved, Trouble> {
        self.with_new_uids("UID COPY", uids, path)
    }

    /// For ever. Without UIDPLUS a server can only clear the whole folder. When somebody else has marked
    /// letters there too, ours stay marked, and nobody shows them: see [`Imap::uids`].
    pub fn delete(&mut self, uids: &[u32]) -> Result<(), Trouble> {
        self.mark(uids, "\\Deleted", true)?;
        if self.can("UIDPLUS") {
            return self.for_uids("UID EXPUNGE", uids, &[]).map(|_| ());
        }
        let marked = self.search(&[Part::Word("DELETED")])?;
        if marked.iter().all(|uid| uids.contains(uid)) {
            self.tell(&[Part::Word("EXPUNGE")])?;
        }
        Ok(())
    }

    /// Puts a letter into a folder. Its old UID is 0.
    pub fn append(
        &mut self,
        path: &str,
        flags: &str,
        at_ms: u64,
        raw: &[u8],
    ) -> Result<Moved, Trouble> {
        let about = format!("({flags}) \"{}\"", write_imap_time(at_ms));
        let parts = [Part::Word("APPEND"), Part::Text(path), Part::Word(&about), Part::Bytes(raw)];
        let code = self.tell(&parts)?;
        let number = |at: usize| code.get(at).and_then(Value::number).map(|it| it as u32);
        Ok(match (code.first(), number(1), number(2)) {
            (Some(name), Some(validity), Some(uid)) if name.is("APPENDUID") => {
                Moved { validity, uids: vec![(0, uid)] }
            }
            _ => Moved::default(),
        })
    }

    fn with_new_uids(&mut self, command: &str, uids: &[u32], path: &str) -> Result<Moved, Trouble> {
        let codes = self.for_uids(command, uids, &[Part::Text(path)])?;
        let mut moved = Moved::default();
        for code in codes {
            if let [name, validity, old, new, ..] = code.as_slice()
                && name.is("COPYUID")
            {
                let (old, new) = (read_uids(&old.text()), read_uids(&new.text()));
                if old.len() == new.len() {
                    moved.validity = validity.number().unwrap_or(0) as u32;
                    moved.uids.extend(old.into_iter().zip(new));
                }
            }
        }
        Ok(moved)
    }

    /// A command for some UIDs, with what follows them. Returns all codes, because the one of a move
    /// comes before its end.
    fn for_uids(
        &mut self,
        command: &str,
        uids: &[u32],
        rest: &[Part],
    ) -> Result<Vec<Code>, Trouble> {
        let uids = write_uids(uids);
        let mut parts = vec![Part::Word(command), Part::Word(&uids)];
        parts.extend(rest);
        let mut codes = Vec::new();
        let last = self.ask(&parts, &mut |values| codes.push(values))?;
        codes.push(last);
        Ok(codes)
    }
}

/// The parts of `* 12 FETCH (…)`.
fn letter(values: &[Value]) -> Option<&[Value]> {
    values.get(1).filter(|name| name.is("FETCH"))?;
    values.get(2).map(Value::list)
}

/// `1:3,7`
fn write_uids(uids: &[u32]) -> String {
    let mut uids = uids.to_vec();
    uids.sort_unstable();
    uids.dedup();
    let mut ranges: Vec<(u32, u32)> = Vec::new();
    for uid in uids {
        match ranges.last_mut() {
            Some((_, last)) if *last + 1 == uid => *last = uid,
            _ => ranges.push((uid, uid)),
        }
    }
    let ranges = ranges.iter().map(|(first, last)| {
        if first == last { first.to_string() } else { format!("{first}:{last}") }
    });
    ranges.collect::<Vec<_>>().join(",")
}

fn read_uids(text: &str) -> Vec<u32> {
    let mut uids = Vec::new();
    for range in text.split(',') {
        let (first, last) = range.split_once(':').unwrap_or((range, range));
        if let (Ok(first), Ok(last)) = (first.parse::<u32>(), last.parse::<u32>())
            && last.saturating_sub(first) < 100_000
        {
            uids.extend(first..=last);
        }
    }
    uids
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uids_go_as_ranges() {
        assert_eq!(write_uids(&[7, 3, 1, 2, 3]), "1:3,7");
        assert_eq!(read_uids("1:3,7"), [1, 2, 3, 7]);
        assert!(read_uids("1:4294967295,x").is_empty());
    }
}
