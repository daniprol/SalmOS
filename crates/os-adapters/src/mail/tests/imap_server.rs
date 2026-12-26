//! A small IMAP server for the tests, with folders that a test can look into and change.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use std::time::Duration;

use crate::mail::imap::parse::{Response, Value, literal_after, read_response};

/// Only so that a broken test ends.
const PATIENCE: Duration = Duration::from_secs(60);

#[derive(Debug, Clone, Default)]
pub struct Letter {
    pub uid: u32,
    pub flags: Vec<String>,
    pub raw: Vec<u8>,
}

#[derive(Debug, Clone, Default)]
pub struct Folder {
    pub path: String,
    /// Such as `\Sent`.
    pub flags: String,
    pub validity: u32,
    pub next: u32,
    pub changes: u64,
    pub letters: Vec<Letter>,
}

pub enum Event {
    Line(Vec<u8>),
    Changed,
    Gone,
}

#[derive(Default)]
pub struct State {
    pub password: String,
    pub abilities: String,
    pub folders: Vec<Folder>,
    /// The next command with this text gets half an answer, and then the connection ends.
    pub cut_at: Option<String>,
    /// Commands with this text get a no.
    pub refuse: Option<String>,
    /// All that was said to the server.
    pub commands: Vec<String>,
    pub connections: Vec<Sender<Event>>,
}

#[derive(Clone)]
pub struct Server {
    pub port: u16,
    state: Arc<(Mutex<State>, Condvar)>,
}

impl State {
    pub fn folder(&mut self, path: &str) -> &mut Folder {
        self.folders.iter_mut().find(|folder| folder.path == path).unwrap()
    }

    pub fn has(&self, text: &str) -> bool {
        self.commands.iter().any(|command| command.contains(text))
    }
}

impl Folder {
    pub fn add(&mut self, raw: &str, flags: &[&str]) -> u32 {
        self.changes += 1;
        self.next += 1;
        let flags = flags.iter().map(|flag| flag.to_string()).collect();
        let raw = raw.as_bytes().to_vec();
        self.letters.push(Letter { uid: self.next - 1, flags, raw });
        self.next - 1
    }

    pub fn subjects(&self) -> Vec<String> {
        let subject = |letter: &Letter| {
            let text = String::from_utf8_lossy(&letter.raw).into_owned();
            text.lines().find_map(|line| Some(line.strip_prefix("Subject: ")?.to_string()))
        };
        self.letters.iter().filter_map(subject).collect()
    }
}

pub const ABILITIES: &str = "IMAP4rev1 IDLE MOVE UIDPLUS SPECIAL-USE CONDSTORE AUTH=PLAIN";

/// A letter as the stand-ins read it.
pub fn letter(id: &str, from: &str, subject: &str, more: &str, text: &str) -> String {
    format!(
        "Message-ID: <{id}>\r\nFrom: {from}\r\nTo: me@here.example\r\nSubject: {subject}\r\n{more}\r\n{text}\r\n"
    )
}

impl Server {
    pub fn start(abilities: &str, folders: &[(&str, &str)]) -> Server {
        let folders = folders.iter().map(|(path, flags)| Folder {
            path: path.to_string(),
            flags: flags.to_string(),
            validity: 7,
            next: 1,
            changes: 1,
            letters: Vec::new(),
        });
        let state = State {
            password: "secret".into(),
            abilities: abilities.into(),
            folders: folders.collect(),
            ..State::default()
        };
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = Server { port, state: Arc::new((Mutex::new(state), Condvar::new())) };
        let shared = server.clone();
        thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let server = shared.clone();
                thread::spawn(move || server.serve(stream));
            }
        });
        server
    }

    /// Looks at the server or changes it. Whoever waits there hears of it.
    pub fn with<T>(&self, change: impl FnOnce(&mut State) -> T) -> T {
        let mut state = self.state.0.lock().unwrap();
        let result = change(&mut state);
        state.connections.retain(|connection| connection.send(Event::Changed).is_ok());
        self.state.1.notify_all();
        result
    }

    /// Waits until the server is like this.
    pub fn until(&self, is_so: impl Fn(&mut State) -> bool) {
        let state = self.state.0.lock().unwrap();
        let waited = self.state.1.wait_timeout_while(state, PATIENCE, |state| !is_so(state));
        let (state, time) = waited.unwrap();
        assert!(!time.timed_out(), "it never came. Commands: {:#?}", state.commands);
    }

    fn serve(&self, mut stream: TcpStream) {
        let (sender, events) = channel();
        self.state.0.lock().unwrap().connections.push(sender.clone());
        let reader = stream.try_clone().unwrap();
        stream.write_all(b"* OK hello\r\n").unwrap();
        thread::spawn(move || read_lines(reader, &sender));
        let mut session = Session { server: self, stream, events, open: None };
        while let Ok(event) = session.events.recv() {
            let Event::Line(line) = event else {
                if matches!(event, Event::Gone) {
                    break;
                }
                continue;
            };
            if session.answer(&line).is_none() {
                break;
            }
        }
        let _ = session.stream.shutdown(std::net::Shutdown::Both);
    }
}

fn read_lines(stream: TcpStream, events: &Sender<Event>) {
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

struct Session<'a> {
    server: &'a Server,
    stream: TcpStream,
    events: Receiver<Event>,
    open: Option<String>,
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
    fn answer(&mut self, line: &[u8]) -> Option<()> {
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

/// `1:3,7` or `5:*`.
pub fn uids(value: &Value) -> impl Fn(u32) -> bool {
    let ranges: Vec<(u32, u32)> = value
        .text()
        .split(',')
        .map(|range| {
            let (first, last) = range.split_once(':').unwrap_or((range, range));
            (first.parse().unwrap(), last.parse().unwrap_or(u32::MAX))
        })
        .collect();
    move |uid| ranges.iter().any(|(first, last)| (*first..=*last).contains(&uid))
}
