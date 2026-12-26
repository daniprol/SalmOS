//! Folders on the server: which there are, opening one, and waiting for news in it.

use std::time::Duration;

use super::parse::{Kind, Response, Value, after};
use super::{Imap, Part, shorten};
use crate::mail::trouble::Trouble;

/// A folder as the server lists it. `path` is its name as the server writes it.
#[derive(Debug, Clone, PartialEq)]
pub struct Listed {
    pub path: String,
    pub delimiter: String,
    /// Such as `\Sent`.
    pub flags: Vec<String>,
}

/// What the server says about a folder when it opens it.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Selected {
    /// Another number than before means that all UIDs are new.
    pub validity: u32,
    /// The UID of the next letter that comes.
    pub next: u32,
    pub count: usize,
    /// Goes up with every change (CONDSTORE). 0 when the server doesn't count them.
    pub changes: u64,
}

impl Imap {
    pub fn folders(&mut self) -> Result<Vec<Listed>, Trouble> {
        let mut parts = vec![Part::Word("LIST"), Part::Text(""), Part::Text("*")];
        if self.can("SPECIAL-USE") && self.can("LIST-EXTENDED") {
            parts.push(Part::Word("RETURN (SPECIAL-USE)"));
        }
        let mut found: Vec<Listed> = Vec::new();
        self.ask(&parts, &mut |values| {
            if let [name, flags, delimiter, path, ..] = values.as_slice()
                && name.is("LIST")
            {
                let path = path.text();
                if !path.is_empty() && !found.iter().any(|known| known.path == path) {
                    let flags = flags.list().iter().map(Value::text).collect();
                    found.push(Listed { path, delimiter: delimiter.text(), flags });
                }
            }
        })?;
        Ok(found)
    }

    /// Opens a folder, also when it is open already: that is how one hears what is new in it.
    pub fn select(&mut self, path: &str) -> Result<Selected, Trouble> {
        let mut parts = vec![Part::Word("SELECT"), Part::Text(path)];
        if self.can("CONDSTORE") {
            parts.push(Part::Word("(CONDSTORE)"));
        }
        self.open = None;
        let mut selected = Selected::default();
        self.ask(&parts, &mut |values| {
            let number = |name: &str| after(&values, name).and_then(Value::number);
            if values.get(1).is_some_and(|word| word.is("EXISTS")) {
                selected.count = values[0].number().unwrap_or(0) as usize;
            } else if let Some(validity) = number("UIDVALIDITY") {
                selected.validity = validity as u32;
            } else if let Some(next) = number("UIDNEXT") {
                selected.next = next as u32;
            } else if let Some(changes) = number("HIGHESTMODSEQ") {
                selected.changes = changes;
            }
        })?;
        self.open = Some((path.into(), selected.validity));
        Ok(selected)
    }

    /// Opens a folder if another one is open. Returns its [`Selected::validity`]. A UID from another one
    /// means another letter.
    pub fn enter(&mut self, path: &str) -> Result<u32, Trouble> {
        match &self.open {
            Some((open, validity)) if open == path => Ok(*validity),
            _ => Ok(self.select(path)?.validity),
        }
    }

    /// The numbers of a folder without opening it, as one text to compare, and how many letters it has.
    pub fn status(&mut self, path: &str) -> Result<(String, usize), Trouble> {
        let mut wanted = "(MESSAGES UIDNEXT UIDVALIDITY UNSEEN".to_string();
        if self.can("CONDSTORE") {
            wanted += " HIGHESTMODSEQ";
        }
        wanted.push(')');
        let mut found = (String::new(), 0);
        let parts = [Part::Word("STATUS"), Part::Text(path), Part::Word(&wanted)];
        self.ask(&parts, &mut |values| {
            if let [name, _, numbers, ..] = values.as_slice()
                && name.is("STATUS")
            {
                let count = after(numbers.list(), "MESSAGES").and_then(Value::number);
                let words: Vec<String> = numbers.list().iter().map(Value::text).collect();
                found = (words.join(" "), count.unwrap_or(0) as usize);
            }
        })?;
        Ok(found)
    }

    pub fn create(&mut self, path: &str) -> Result<(), Trouble> {
        self.tell(&[Part::Word("CREATE"), Part::Text(path)])?;
        // Some programs show only folders with this mark. Without it, everything works here.
        match self.tell(&[Part::Word("SUBSCRIBE"), Part::Text(path)]) {
            Err(Trouble::No(_)) | Ok(_) => Ok(()),
            Err(trouble) => Err(trouble),
        }
    }

    /// Lets the server tell what changes in the open folder (IDLE, RFC 2177), until something does or
    /// `go_on` says no. That is asked after every `tick`. Returns whether something changed.
    pub fn wait(
        &mut self,
        tick: Duration,
        go_on: &mut dyn FnMut() -> bool,
    ) -> Result<bool, Trouble> {
        let mut has_news = false;
        let tag = self.send(&[Part::Word("IDLE")], &mut |values| has_news |= is_news(&values))?;
        self.wait_for_more(&tag, &mut |values| has_news |= is_news(&values))?;
        while !has_news && go_on() {
            // Its answers here are one line each.
            let Some(line) = self.line.read_line_within(tick)? else { continue };
            match super::read_response(&line) {
                Response::Data(values) => has_news = is_news(&values),
                Response::Status { tag: _, kind: Kind::Bye, text, .. } => {
                    self.stop_at_bye(Kind::Bye, &shorten(&text))?;
                }
                _ => {}
            }
        }
        self.line.write(b"DONE\r\n")?;
        self.finish(&tag, &mut |values| has_news |= is_news(&values))?;
        Ok(has_news)
    }
}

/// `* 5 EXISTS`, `* 3 EXPUNGE`, `* 3 FETCH (FLAGS (\Seen))` or `* VANISHED 7`.
fn is_news(values: &[Value]) -> bool {
    let names = ["EXISTS", "EXPUNGE", "FETCH"];
    values.first().is_some_and(|name| name.is("VANISHED"))
        || values.get(1).is_some_and(|name| names.iter().any(|known| name.is(known)))
}
