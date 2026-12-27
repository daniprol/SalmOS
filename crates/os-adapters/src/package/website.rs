//! A website on this computer, for tests.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::thread;

/// Gives each path its answer, and 404 to the others. Returns the address, such as `http://127.0.0.1:4000`.
pub fn website(answers: Vec<(String, Vec<u8>)>) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    // It goes on until the tests end.
    thread::spawn(move || {
        for visitor in listener.incoming() {
            let mut visitor = visitor.unwrap();
            let mut question = Vec::new();
            while !question.ends_with(b"\r\n\r\n") {
                let mut byte = [0];
                visitor.read_exact(&mut byte).unwrap();
                question.push(byte[0]);
            }
            let question = String::from_utf8(question).unwrap();
            let path = question.split(' ').nth(1).unwrap();
            let answer = answers.iter().find(|(known, _)| known == path);
            let answer = answer.map_or_else(|| page("404 Not Found", b""), |(_, it)| it.clone());
            // The other end hangs up when the file is too large.
            let _ = visitor.write_all(&answer);
        }
    });
    address
}

pub fn page(status: &str, body: &[u8]) -> Vec<u8> {
    let length = body.len();
    let head =
        format!("HTTP/1.1 {status}\r\nContent-Length: {length}\r\nConnection: close\r\n\r\n");
    [head.as_bytes(), body].concat()
}
