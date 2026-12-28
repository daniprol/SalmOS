//! A web server on this computer that answers each request with what a function says.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::Arc;
use std::thread;

use serde_json::Value;

/// A request of the client under test.
pub struct Asked {
    /// Such as `POST /mcp?key=1`.
    pub what: String,
    /// In lower case, but for the values.
    pub headers: Vec<(String, String)>,
    pub body: String,
}

impl Asked {
    pub fn header(&self, name: &str) -> &str {
        self.headers.iter().find(|(it, _)| it == name).map_or("", |(_, value)| value)
    }

    pub fn json(&self) -> Value {
        serde_json::from_str(&self.body).unwrap_or_default()
    }
}

/// A status with more headers, and a body in JSON.
pub struct Said(pub String, pub Value);

impl Said {
    pub fn ok(body: Value) -> Self {
        Said("200 OK".into(), body)
    }

    pub fn no(status: &str) -> Self {
        Said(status.into(), Value::Null)
    }
}

/// Serves until the tests end. Returns the address, which `answer` also gets.
pub fn serve(answer: impl Fn(&str, &Asked) -> Said + Send + Sync + 'static) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    let (own, answer) = (address.clone(), Arc::new(answer));
    thread::spawn(move || {
        for stream in listener.incoming().map_while(Result::ok) {
            let (own, answer) = (own.clone(), answer.clone());
            thread::spawn(move || {
                // The client may leave at any time.
                let _ = one(stream, |asked| answer(&own, asked));
            });
        }
    });
    address
}

fn one(mut stream: TcpStream, answer: impl Fn(&Asked) -> Said) -> std::io::Result<()> {
    let mut reader = BufReader::new(stream.try_clone()?);
    let mut lines = Vec::new();
    loop {
        let mut line = String::new();
        reader.read_line(&mut line)?;
        if line.trim().is_empty() {
            break;
        }
        lines.push(line.trim().to_string());
    }
    let Some(first) = lines.first() else { return Ok(()) };
    let headers = lines[1..].iter().filter_map(|line| line.split_once(':'));
    let headers = headers.map(|(name, value)| (name.to_lowercase(), value.trim().into()));
    let mut asked = Asked {
        what: first.trim_end_matches(" HTTP/1.1").into(),
        headers: headers.collect(),
        body: String::new(),
    };
    let length = asked.header("content-length").parse().unwrap_or(0);
    reader.take(length).read_to_string(&mut asked.body)?;
    let Said(status, body) = answer(&asked);
    let body = if body.is_null() { String::new() } else { body.to_string() };
    let head = "content-type: application/json\r\nconnection: close\r\ncontent-length";
    write!(stream, "HTTP/1.1 {status}\r\n{head}: {}\r\n\r\n{body}", body.len())
}
