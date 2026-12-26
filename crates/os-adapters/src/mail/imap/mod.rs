//! A small client for IMAP (RFC 9051 and 3501), which knows only what the engine needs.
//!
//! - [`parse`]: reads the answers.
//! - [`names`]: names of folders and what they are for.
//! - [`login`]: gets in.
//! - [`folders`]: finds, opens and makes folders, and waits for news.
//! - [`letters`]: reads and changes letters. They always go by their UID.

mod folders;
mod letters;
mod login;
pub mod names;
pub mod parse;

pub use folders::Listed;
pub use letters::{Fetched, Moved, flag};

use os_core::{tr, tr_with};
use parse::{Kind, Response, Value, literal_after, read_response};

use super::line::Line;
use super::trouble::Trouble;

/// What came with the end of a command, such as `[COPYUID 1 2 3]`.
type Code = Vec<Value>;

pub struct Imap {
    line: Line,
    /// Numbers the commands.
    count: u64,
    /// What the server can do, such as `IDLE`, in capital letters.
    abilities: Vec<String>,
    /// The folder that is open, and the number for the count of its UIDs.
    open: Option<(String, u32)>,
}

/// A part of a command. Text of people can have anything in it, so it goes as bytes with their number.
#[derive(Clone, Copy)]
enum Part<'a> {
    /// Written as it is.
    Word(&'a str),
    Text(&'a str),
    Bytes(&'a [u8]),
}

impl Imap {
    pub fn can(&self, ability: &str) -> bool {
        self.abilities.iter().any(|known| known == ability)
    }

    pub fn host(&self) -> &str {
        self.line.host()
    }

    /// A command of which only the success counts.
    fn tell(&mut self, parts: &[Part]) -> Result<Code, Trouble> {
        self.ask(parts, &mut |_| {})
    }

    /// Sends a command and gives every answer to `data` until the server is done.
    fn ask(&mut self, parts: &[Part], data: &mut dyn FnMut(Vec<Value>)) -> Result<Code, Trouble> {
        let tag = self.send(parts, data)?;
        self.finish(&tag, data)
    }

    fn next_tag(&mut self) -> String {
        self.count += 1;
        format!("s{}", self.count)
    }

    fn send(
        &mut self,
        parts: &[Part],
        data: &mut dyn FnMut(Vec<Value>),
    ) -> Result<String, Trouble> {
        let tag = self.next_tag();
        let mut bytes = tag.clone().into_bytes();
        for part in parts {
            bytes.push(b' ');
            let literal = match part {
                Part::Word(word) => {
                    bytes.extend(word.bytes().filter(|byte| !matches!(byte, b'\r' | b'\n')));
                    continue;
                }
                Part::Text(text) if is_simple(text) => {
                    bytes.push(b'"');
                    bytes.extend(text.replace('\\', "\\\\").replace('"', "\\\"").bytes());
                    bytes.push(b'"');
                    continue;
                }
                Part::Text(text) => text.as_bytes(),
                Part::Bytes(bytes) => bytes,
            };
            bytes.extend(format!("{{{}}}\r\n", literal.len()).bytes());
            self.line.write(&bytes)?;
            self.wait_for_more(&tag, data)?;
            bytes = literal.to_vec();
        }
        bytes.extend(b"\r\n");
        self.line.write(&bytes)?;
        Ok(tag)
    }

    /// Waits until the server wants more. An answer that ends the command instead is an error.
    fn wait_for_more(
        &mut self,
        tag: &str,
        data: &mut dyn FnMut(Vec<Value>),
    ) -> Result<String, Trouble> {
        loop {
            match self.read()? {
                Response::More(text) => return Ok(text),
                Response::Data(values) => data(values),
                Response::Status { tag: ended, kind, code, text } => {
                    self.note(&code);
                    if ended == tag {
                        return Err(self.no(&text));
                    }
                    self.stop_at_bye(kind, &text)?;
                }
            }
        }
    }

    fn finish(&mut self, tag: &str, data: &mut dyn FnMut(Vec<Value>)) -> Result<Code, Trouble> {
        loop {
            match self.read()? {
                Response::More(_) => {}
                Response::Data(values) => data(values),
                Response::Status { tag: ended, kind, code, text } => {
                    self.note(&code);
                    if ended == tag {
                        return if kind == Kind::Ok { Ok(code) } else { Err(self.no(&text)) };
                    }
                    self.stop_at_bye(kind, &text)?;
                    // Such as `* OK [UIDNEXT 5]`, which belongs to the answer.
                    if !code.is_empty() {
                        data(code);
                    }
                }
            }
        }
    }

    /// One whole answer with its literals.
    fn read(&mut self) -> Result<Response, Trouble> {
        let mut bytes = self.line.read_line()?;
        while let Some(count) = literal_after(&bytes) {
            bytes.extend(b"\r\n");
            bytes.extend(self.line.read_exactly(count)?);
            bytes.extend(self.line.read_line()?);
        }
        Ok(read_response(&bytes))
    }

    /// Servers tell what they can do whenever they like.
    fn note(&mut self, code: &[Value]) {
        if code.first().is_some_and(|name| name.is("CAPABILITY")) {
            self.abilities = code.iter().skip(1).map(|it| it.text().to_uppercase()).collect();
        }
    }

    fn stop_at_bye(&self, kind: Kind, text: &str) -> Result<(), Trouble> {
        if kind != Kind::Bye {
            return Ok(());
        }
        Err(Trouble::Offline(tr_with(
            "{server} ended the connection: {why}",
            &[("server", &self.host()), ("why", &shorten(text))],
        )))
    }

    fn no(&self, text: &str) -> Trouble {
        let why =
            if text.is_empty() { tr("it gives no reason").to_string() } else { shorten(text) };
        Trouble::No(tr_with("{server} said no: {why}", &[("server", &self.host()), ("why", &why)]))
    }
}

/// Text that can go between quotes.
fn is_simple(text: &str) -> bool {
    text.len() < 1000 && text.bytes().all(|byte| matches!(byte, b' '..=b'~'))
}

/// The longest text of a server that a person has to read.
pub fn shorten(text: &str) -> String {
    text.chars().filter(|letter| !letter.is_control()).take(300).collect()
}
