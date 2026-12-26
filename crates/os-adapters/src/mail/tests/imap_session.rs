//! One connection to the IMAP server of the tests: reads commands and says the answers.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::sync::mpsc::{Receiver, Sender};

use super::imap_server::{Event, Server};
use crate::mail::imap::parse::{Response, literal_after, read_response};

pub fn read_lines(stream: TcpStream, events: &Sender<Event>) {
    let mut writer = stream.try_clone().unwrap();
    let mut reader = BufReader::new(stream);
    loop {
        let mut line = Vec::new();
        loop {
            let mut part = Vec::new();
            if !matches!(reader.read_until(b'\n', &mut part), Ok(count) if count > 0) {
                let _ = events.send(Event::Gone);
                return;
            }
            line.extend(&part);
            let Some(count) = literal_after(part.trim_ascii_end()) else { break };
            let _ = writer.write_all(b"+ go on\r\n");
            let mut bytes = vec![0; count];
            if reader.read_exact(&mut bytes).is_err() {
                return;
            }
            line.extend(bytes);
        }
        if events.send(Event::Line(line)).is_err() {
            return;
        }
    }
}

pub struct Session<'a> {
    pub server: &'a Server,
    pub stream: TcpStream,
    pub events: Receiver<Event>,
    pub open: Option<String>,
}

impl Session<'_> {
    fn say(&mut self, bytes: impl AsRef<[u8]>) -> Option<()> {
        self.stream.write_all(bytes.as_ref()).ok()
    }

    fn next_line(&mut self) -> Option<String> {
        loop {
            match self.events.recv().ok()? {
                Event::Line(line) => return Some(String::from_utf8_lossy(&line).trim().into()),
                Event::Gone => return None,
                Event::Changed => {}
            }
        }
    }

    /// `None` ends the connection.
    pub fn answer(&mut self, line: &[u8]) -> Option<()> {
        let end = line.iter().position(|byte| *byte == b' ')?;
        let tag = String::from_utf8_lossy(&line[..end]).into_owned();
        let command = String::from_utf8_lossy(&line[end + 1..]).trim().to_string();
        let Response::Data(words) = read_response(&[b"* ", &line[end + 1..]].concat()) else {
            return None;
        };
        let mut name = words.first()?.text().to_uppercase();
        let mut rest = &words[1..];
        if name == "UID" {
            name = format!("UID {}", rest[0].text().to_uppercase());
            rest = &rest[1..];
        }
        let is_login = matches!(name.as_str(), "LOGIN" | "AUTHENTICATE");
        let (abilities, cut, refuse) = self.server.with(|state| {
            state.commands.push(if is_login { name.clone() } else { command.clone() });
            let cut = state.cut_at.take_if(|text| command.contains(text.as_str())).is_some();
            let refuse = state.refuse.as_ref().is_some_and(|text| command.contains(text.as_str()));
            (state.abilities.clone(), cut, refuse)
        });
        if refuse {
            return self.say(format!("{tag} NO [CANNOT] not here\r\n"));
        }
        let mut code = String::new();
        let answer: Vec<u8> = match name.as_str() {
            "CAPABILITY" => format!("* CAPABILITY {abilities}\r\n").into_bytes(),
            "AUTHENTICATE" => {
                self.say("+ \r\n")?;
                let proof = self.next_line()?;
                let password = self.server.with(|state| state.password.clone());
                let expected = base64::Engine::encode(
                    &base64::prelude::BASE64_STANDARD,
                    format!("\0me@here.example\0{password}"),
                );
                if proof != expected {
                    let no = "NO [AUTHENTICATIONFAILED] Invalid credentials (secret-wrong)";
                    return self.say(format!("{tag} {no}\r\n"));
                }
                Vec::new()
            }
            "IDLE" => {
                self.say("+ idling\r\n")?;
                self.idle()?;
                Vec::new()
            }
            _ => {
                let open = self.open.clone();
                let (answer, given, open) =
                    self.server.with(|state| super::imap_words::run(state, &name, rest, open));
                code = given;
                self.open = open;
                answer
            }
        };
        if cut {
            self.say(&answer[..answer.len() / 2]);
            return None;
        }
        self.say(answer)?;
        self.say(format!("{tag} OK {code}done\r\n"))
    }

    /// Tells how many letters there are whenever something changes, until the client is done.
    fn idle(&mut self) -> Option<()> {
        let count = |server: &Server, open: &Option<String>| {
            let mut state = server.state.0.lock().unwrap();
            let folder = open.as_deref().map(|path| state.folder(path));
            folder.map_or((0, 0), |folder| (folder.letters.len(), folder.changes))
        };
        let mut before = count(self.server, &self.open);
        loop {
            match self.events.recv().ok()? {
                Event::Line(_) => return Some(()),
                Event::Gone => return None,
                Event::Changed => {}
            }
            let now = count(self.server, &self.open);
            if now != before {
                before = now;
                self.say(format!("* {} EXISTS\r\n", now.0))?;
            }
        }
    }
}
