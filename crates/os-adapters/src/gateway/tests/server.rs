//! A tiny server on this computer that plays the provider.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::thread::{self, JoinHandle};

use super::*;

/// One request as the server saw it. The header names are in lower case.
pub(crate) struct Seen {
    pub head: String,
    pub body: Value,
    /// The body as it came.
    pub text: String,
}

/// Gives one of the answers to each request, in order. Joining it returns the requests. The
/// status can have more headers after a line break.
pub(crate) fn serve(answers: Vec<(&'static str, Value)>) -> (String, JoinHandle<Vec<Seen>>) {
    serve_bytes(answers.iter().map(|(status, answer)| whole(status, answer)).collect())
}

/// The same with complete HTTP responses. The connection is closed after each one.
pub(crate) fn serve_bytes(answers: Vec<Vec<u8>>) -> (String, JoinHandle<Vec<Seen>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let server = thread::spawn(move || {
        answers.iter().map(|answer| respond(listener.accept().unwrap().0, answer)).collect()
    });
    (url, server)
}

pub(crate) fn whole(status: &str, answer: &Value) -> Vec<u8> {
    let answer = answer.to_string();
    let length = answer.len();
    let head = format!("HTTP/1.1 {status}\r\ncontent-length: {length}\r\nconnection: close");
    format!("{head}\r\n\r\n{answer}").into_bytes()
}

/// A stream in HTTP chunks of a few bytes, so that they end in the middle of words and letters.
pub(super) fn chunked(events: &str) -> Vec<u8> {
    let mut answer = cut_off(events);
    answer.extend_from_slice(b"0\r\n\r\n");
    answer
}

/// The same, but the connection breaks where the next chunk should be.
pub(super) fn cut_off(events: &str) -> Vec<u8> {
    let mut answer = b"HTTP/1.1 200 OK\r\ncontent-type: text/event-stream; charset=utf-8\r\n\
        transfer-encoding: chunked\r\n\r\n"
        .to_vec();
    for piece in events.as_bytes().chunks(7) {
        answer.extend_from_slice(format!("{:x}\r\n", piece.len()).as_bytes());
        answer.extend_from_slice(piece);
        answer.extend_from_slice(b"\r\n");
    }
    answer
}

fn respond(mut stream: TcpStream, answer: &[u8]) -> Seen {
    let mut reader = BufReader::new(stream.try_clone().unwrap());
    let mut head = String::new();
    while !head.ends_with("\r\n\r\n") {
        assert_ne!(reader.read_line(&mut head).unwrap(), 0, "the request ended early");
    }
    let head = head.to_lowercase();
    let length = head.lines().find_map(|line| line.strip_prefix("content-length: "));
    let mut body = vec![0; length.map_or(0, |length| length.parse().unwrap())];
    reader.read_exact(&mut body).unwrap();
    stream.write_all(answer).unwrap();
    let text = String::from_utf8(body).unwrap();
    Seen { head, body: serde_json::from_str(&text).unwrap_or_default(), text }
}

pub(super) fn brain(provider: Provider, base_url: String) -> Gateway {
    let mut brain = Gateway::new(GatewayConfig { base_url, ..config(provider) });
    brain.transport.first_pause = Duration::ZERO;
    brain
}

/// Events as a provider sends them, with the names that only some providers use.
pub(super) fn events(events: &[Value]) -> String {
    let event = |event: &Value| match event["type"].as_str() {
        Some(name) => format!("event: {name}\ndata: {event}\n\n"),
        None => format!("data: {event}\n\n"),
    };
    events.iter().map(event).collect()
}
