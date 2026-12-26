//! The connection against small servers in this program, with and without encryption.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, OnceLock};
use std::thread;
use std::time::Duration;

use rcgen::generate_simple_self_signed;
use tempfile::TempDir;
use tokio_rustls::rustls::crypto::aws_lc_rs::default_provider;
use tokio_rustls::rustls::pki_types::{CertificateDer, PrivatePkcs8KeyDer};
use tokio_rustls::rustls::{RootCertStore, ServerConfig, ServerConnection, StreamOwned};

use super::*;

/// Only as long as a broken test waits.
const PATIENCE: Duration = Duration::from_secs(20);

struct Person {
    link: ChatLink,
    news: Receiver<ChatNews>,
    _folder: TempDir,
}

impl Person {
    fn connect(
        port: u16,
        sign_in: ChatSignIn,
        tls: Option<fn() -> Result<ClientConfig, String>>,
    ) -> Person {
        let folder = tempfile::tempdir().unwrap();
        let keys = Keys::in_file(folder.path().join("keys.json"));
        keys.keep("chat.test", "secret words").unwrap();
        let network = Network {
            id: "test".into(),
            name: "Test".into(),
            host: "localhost".into(),
            port,
            tls: tls.is_some(),
            nick: "dani".into(),
            account: String::new(),
            sign_in,
        };
        let (sender, news) = channel();
        let connect = with_tls(Arc::new(keys), tls.unwrap_or(wire::trusted_by_computer));
        let link = connect(network, Box::new(move |it| drop(sender.send(it))));
        Person { link, news, _folder: folder }
    }

    fn next(&self) -> ChatNews {
        self.news.recv_timeout(PATIENCE).unwrap()
    }

    /// All lines up to the one with these words.
    fn lines_until(&self, words: &str) -> Vec<String> {
        let mut all = Vec::new();
        while !all.iter().any(|line: &String| line.contains(words)) {
            match self.next() {
                ChatNews::Lines { lines, .. } => all.extend(lines),
                other => panic!("{other:?} instead of lines"),
            }
        }
        all
    }

    fn say(&self, line: &str) {
        (self.link.order)(ChatOrder::Line(line.into()));
    }
}

fn listen() -> (TcpListener, u16) {
    let listener = TcpListener::bind("localhost:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    (listener, port)
}

/// Reads up to the line that starts with `start`, and returns it.
fn hear(socket: &mut BufReader<impl Read>, start: &str) -> String {
    loop {
        let mut line = String::new();
        assert!(socket.read_line(&mut line).unwrap() > 0, "it hung up before {start}");
        if line.starts_with(start) {
            return line.trim_end().into();
        }
    }
}

fn let_in(socket: &mut BufReader<TcpStream>) {
    hear(socket, "USER");
    socket.get_mut().write_all(b":s 001 dani :Welcome\r\n").unwrap();
}

#[test]
fn a_whole_visit() {
    let (listener, port) = listen();
    let server = thread::spawn(move || {
        let mut socket = BufReader::new(listener.accept().unwrap().0);
        let_in(&mut socket);
        assert_eq!(hear(&mut socket, "JOIN"), "JOIN #salmos");
        // A ping is answered, and a line can come in two pieces.
        socket.get_mut().write_all(b":s 332 dani #salmos :Wel").unwrap();
        socket
            .get_mut()
            .write_all(b"come\r\nPING :12 34\r\n:ana!a@h PRIVMSG #salmos :hi\r\n")
            .unwrap();
        assert_eq!(hear(&mut socket, "PONG"), "PONG :12 34");
        hear(&mut socket, "QUIT")
    });
    let person = Person::connect(port, ChatSignIn::None, None);
    assert_eq!(person.next(), ChatNews::Connecting);
    assert_eq!(person.next(), ChatNews::Ready { nick: "dani".into(), abilities: Vec::new() });
    person.say("JOIN #salmos");
    let lines = person.lines_until("PRIVMSG");
    assert_eq!(lines[1..], [":s 332 dani #salmos :Welcome", ":ana!a@h PRIVMSG #salmos :hi"]);
    (person.link.order)(ChatOrder::Leave("see you".into()));
    assert_eq!(server.join().unwrap(), "QUIT :see you");
    assert!(person.news.recv_timeout(PATIENCE).is_err(), "whoever leaves hears no more");
}

#[test]
fn it_comes_back_after_a_break_with_the_reason() {
    let (listener, port) = listen();
    thread::spawn(move || {
        let mut socket = BufReader::new(listener.accept().unwrap().0);
        let_in(&mut socket);
        socket.get_mut().write_all(b"ERROR :Closing link: restart\r\n").unwrap();
    });
    let person = Person::connect(port, ChatSignIn::None, None);
    person.next();
    person.next();
    person.lines_until("Welcome");
    let reason = "Closing link: restart".to_string();
    assert_eq!(person.next(), ChatNews::Lost { reason, again_in_s: Some(FIRST_WAIT_S) });
}

/// Only on Linux do words that came before the break always stay readable.
#[cfg(target_os = "linux")]
#[test]
fn who_is_thrown_out_at_once_hears_why() {
    let (listener, port) = listen();
    thread::spawn(move || {
        let mut socket = listener.accept().unwrap().0;
        socket.write_all(b":s 465 * :Too many connections\r\n").unwrap();
    });
    let person = Person::connect(port, ChatSignIn::None, None);
    person.next();
    let lost = person.next();
    let ChatNews::Lost { reason, again_in_s: None } = &lost else { panic!("{lost:?}") };
    assert!(reason.contains("Too many connections"), "{reason}");
}

#[test]
fn a_refused_password_ends_it_and_is_never_repeated() {
    let (listener, port) = listen();
    thread::spawn(move || {
        let mut socket = BufReader::new(listener.accept().unwrap().0);
        hear(&mut socket, "PASS :secret words");
        // Like real servers, it answers when it knows everything. Hanging up on words that it has not
        // read would throw away its own answer on Windows.
        hear(&mut socket, "USER");
        socket.get_mut().write_all(b":s 464 dani :No\r\n").unwrap();
    });
    let person = Person::connect(port, ChatSignIn::Server, None);
    person.next();
    assert!(matches!(person.next(), ChatNews::Lost { again_in_s: None, .. }));

    let (listener, port) = listen();
    thread::spawn(move || {
        let mut socket = BufReader::new(listener.accept().unwrap().0);
        let_in(&mut socket);
        let line = hear(&mut socket, "PRIVMSG NickServ");
        let answer = format!(":dani!d@h {line}\r\n:NickServ!n@s NOTICE dani :Hello\r\n");
        socket.get_mut().write_all(answer.as_bytes()).unwrap();
        hear(&mut socket, "QUIT");
    });
    let person = Person::connect(port, ChatSignIn::NickServ, None);
    let lines = person.next_lines_after_welcome();
    assert!(lines.iter().any(|line| line.ends_with(":IDENTIFY dani ********")), "{lines:?}");
}

impl Person {
    fn next_lines_after_welcome(&self) -> Vec<String> {
        self.next();
        assert!(matches!(self.next(), ChatNews::Ready { .. }));
        self.lines_until("Hello")
    }
}

/// The certificate of the test server, and its key.
fn certificate() -> &'static (CertificateDer<'static>, Vec<u8>) {
    static MADE: OnceLock<(CertificateDer, Vec<u8>)> = OnceLock::new();
    MADE.get_or_init(|| {
        let made = generate_simple_self_signed(["localhost".to_string()]).unwrap();
        (made.cert.der().clone(), made.signing_key.serialize_der())
    })
}

fn trusts_test_server() -> Result<ClientConfig, String> {
    let mut roots = RootCertStore::empty();
    roots.add(certificate().0.clone()).unwrap();
    let builder = ClientConfig::builder_with_provider(Arc::new(default_provider()));
    let builder = builder.with_safe_default_protocol_versions().unwrap();
    Ok(builder.with_root_certificates(roots).with_no_client_auth())
}

fn safe_server(listener: TcpListener) -> impl FnOnce() {
    move || {
        let (certificate, key) = certificate();
        let key = PrivatePkcs8KeyDer::from(key.clone()).into();
        let config = ServerConfig::builder_with_provider(Arc::new(default_provider()))
            .with_safe_default_protocol_versions()
            .unwrap()
            .with_no_client_auth()
            .with_single_cert(vec![certificate.clone()], key)
            .unwrap();
        let connection = ServerConnection::new(Arc::new(config)).unwrap();
        let socket = StreamOwned::new(connection, listener.accept().unwrap().0);
        let mut socket = BufReader::new(socket);
        let mut line = String::new();
        // A client that doesn't trust the server says nothing.
        while matches!(socket.read_line(&mut line), Ok(1..)) {
            if line.starts_with("USER") {
                socket.get_mut().write_all(b":s 001 dani :Welcome\r\n").unwrap();
                socket.get_mut().flush().unwrap();
            }
            line.clear();
        }
    }
}

#[test]
fn an_encrypted_connection_needs_a_certificate_that_the_computer_trusts() {
    let (listener, port) = listen();
    thread::spawn(safe_server(listener));
    let person = Person::connect(port, ChatSignIn::None, Some(trusts_test_server));
    person.next();
    assert!(matches!(person.next(), ChatNews::Ready { .. }));

    let (listener, port) = listen();
    thread::spawn(safe_server(listener));
    let person = Person::connect(port, ChatSignIn::None, Some(wire::trusted_by_computer));
    person.next();
    let lost = person.next();
    let ChatNews::Lost { reason, .. } = &lost else { panic!("{lost:?}") };
    assert!(reason.starts_with("no safe connection to localhost"), "{reason}");
}
