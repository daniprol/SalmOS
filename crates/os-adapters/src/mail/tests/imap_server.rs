//! A small IMAP server for the tests, with folders that a test can look into and change.

use std::io::Write;
use std::net::{TcpListener, TcpStream};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use std::time::Duration;

use super::imap_session::{Session, read_lines};
use crate::mail::imap::parse::Value;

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
    pub state: Arc<(Mutex<State>, Condvar)>,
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
