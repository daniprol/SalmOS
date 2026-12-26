//! A small SMTP server for the tests, which keeps what it gets.

use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::thread;

#[derive(Default)]
pub struct State {
    pub password: String,
    /// `(from, to, letter)`
    pub letters: Vec<(String, Vec<String>, String)>,
    /// The answer to a receiver with this address.
    pub refuse: Option<(String, &'static str)>,
    /// Ends the connection after the letter, without an answer.
    pub is_silent: bool,
    /// Ends connections before they begin.
    pub is_closed: bool,
    /// The next connection tells here that it came, and hears nothing before the other one says so.
    pub hold: Option<(Sender<()>, Receiver<()>)>,
}

#[derive(Clone)]
pub struct Server {
    pub port: u16,
    pub state: Arc<Mutex<State>>,
}

impl Server {
    pub fn start() -> Server {
        let state = State { password: "secret".into(), ..State::default() };
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = Server { port, state: Arc::new(Mutex::new(state)) };
        let shared = server.clone();
        thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let server = shared.clone();
                thread::spawn(move || server.serve(stream));
            }
        });
        server
    }

    pub fn with<T>(&self, change: impl FnOnce(&mut State) -> T) -> T {
        change(&mut self.state.lock().unwrap())
    }

    /// Holds the next connection. Returns what says that it came, and what lets it go on.
    pub fn hold(&self) -> (Receiver<()>, Sender<()>) {
        let ((came, comes), (go, goes)) = (channel(), channel());
        self.with(|state| state.hold = Some((came, goes)));
        (comes, go)
    }

    fn serve(&self, stream: TcpStream) -> Option<()> {
        if self.with(|state| state.is_closed) {
            return None;
        }
        if let Some((came, goes)) = self.with(|state| state.hold.take()) {
            came.send(()).ok()?;
            goes.recv().ok()?;
        }
        let mut writer = stream.try_clone().ok()?;
        let mut lines = BufReader::new(stream).lines();
        let mut say = move |text: &str| writer.write_all(format!("{text}\r\n").as_bytes()).ok();
        let (mut from, mut to) = (String::new(), Vec::new());
        say("220 hello")?;
        while let Some(Ok(line)) = lines.next() {
            let address = || line.split(['<', '>']).nth(1).unwrap_or_default().to_string();
            if line.starts_with("EHLO") {
                say("250-here\r\n250-SIZE 1000000\r\n250 AUTH PLAIN LOGIN")?;
            } else if let Some(proof) = line.strip_prefix("AUTH PLAIN ") {
                let password = self.with(|state| state.password.clone());
                let expected = format!("\0me@here.example\0{password}");
                let expected = base64::Engine::encode(&base64::prelude::BASE64_STANDARD, expected);
                say(if proof == expected { "235 in" } else { "535 5.7.8 wrong" })?;
            } else if line.starts_with("MAIL FROM") {
                from = address();
                say("250 fine")?;
            } else if line.starts_with("RCPT TO") {
                let refuse = self.with(|state| state.refuse.clone());
                match refuse.filter(|(refused, _)| *refused == address()) {
                    Some((_, answer)) => say(answer)?,
                    None => {
                        to.push(address());
                        say("250 fine")?;
                    }
                }
            } else if line == "DATA" {
                say("354 go on")?;
                let mut letter = String::new();
                while let Some(Ok(line)) = lines.next()
                    && line != "."
                {
                    letter += line.strip_prefix('.').unwrap_or(&line);
                    letter += "\n";
                }
                let is_silent = self.with(|state| {
                    let to = std::mem::take(&mut to);
                    state.letters.push((std::mem::take(&mut from), to, letter));
                    state.is_silent
                });
                if is_silent {
                    return None;
                }
                say("250 sent")?;
            } else if line == "QUIT" {
                return None;
            } else {
                say("500 what?")?;
            }
        }
        None
    }
}
