//! Reads an answer while it arrives, and puts the pieces together to the same JSON that an answer in
//! one piece has. So nothing after this has to know how the answer came.
//!
//! All providers send server-sent events: lines that begin with `data:`, and an empty line after each
//! event. What is in them differs: see `messages` for Anthropic, `responses` for OpenAI, and `chat`
//! for Gemini and own servers.

use std::io::{self, BufRead};
use std::time::Instant;

use os_core::Progress;
use serde_json::Value;

use super::provider::Provider;

mod chat;
mod messages;
mod responses;

/// What is there of an answer.
#[derive(Default)]
struct Partial {
    /// In the JSON of an answer in one piece. Only good once the state is not `Open` any more.
    answer: Value,
    state: State,
}

#[derive(Default, PartialEq)]
enum State {
    /// Something is still missing.
    #[default]
    Open,
    /// The model is done, but the number of tokens may follow.
    Whole,
    /// Nothing follows, so there is no need to wait for the end of the connection.
    Over,
}

/// Who waits for the answer.
pub(super) struct Listener<'a> {
    tell: &'a mut dyn FnMut(Progress),
    /// When the model began to answer: with a thought, a word or a call.
    pub first: Option<Instant>,
}

impl<'a> Listener<'a> {
    pub fn new(tell: &'a mut dyn FnMut(Progress)) -> Self {
        Listener { tell, first: None }
    }

    /// The model has begun, but there may be nothing to show yet, such as hidden thinking.
    fn begin(&mut self) {
        self.first.get_or_insert_with(Instant::now);
    }

    /// Servers also send empty pieces, only to show that they are still there.
    fn think(&mut self, text: &str) {
        self.begin();
        if !text.is_empty() {
            (self.tell)(Progress::Thinking(text.into()));
        }
    }

    fn say(&mut self, text: &str) {
        self.begin();
        if !text.is_empty() {
            (self.tell)(Progress::Saying(text.into()));
        }
    }

    /// The first piece of a call may be empty, because the name alone is news.
    fn call(&mut self, tool: &str, input: &str) {
        self.begin();
        (self.tell)(Progress::Calling { tool: tool.into(), input: input.into() });
    }
}

/// Why there is no whole answer.
#[derive(Debug)]
pub(super) enum Broken {
    Connection(io::Error),
    NotJson(serde_json::Error),
    /// The server says so itself. It may work a moment later when `is_passing`.
    Server {
        text: String,
        is_passing: bool,
    },
    /// The stream ended like a good one, but the answer was not complete.
    NoEnd,
}

/// Reads until the answer is complete. Half an answer is always an error.
pub(super) fn collect(
    provider: Provider,
    mut reader: impl BufRead,
    listener: &mut Listener,
) -> Result<Value, Broken> {
    let mut partial = Partial::default();
    while partial.state != State::Over {
        let Some(data) = next_event(&mut reader).map_err(Broken::Connection)? else { break };
        if data == b"[DONE]" {
            break;
        }
        let event: Value = serde_json::from_slice(&data).map_err(Broken::NotJson)?;
        if let Some(problem) = problem(&event) {
            return Err(problem);
        }
        match provider {
            Provider::Anthropic => messages::add(&mut partial, &event, listener)?,
            Provider::OpenAi => responses::add(&mut partial, &event, listener)?,
            Provider::Gemini | Provider::OwnServer => chat::add(&mut partial, &event, listener),
        }
    }
    if partial.state == State::Open { Err(Broken::NoEnd) } else { Ok(partial.answer) }
}

/// The data of the next event, or `None` at the end. It works with bytes, because a piece of the
/// network can end in the middle of a letter. Names of events and comments are left out: what
/// matters is also in the data.
fn next_event(reader: &mut impl BufRead) -> io::Result<Option<Vec<u8>>> {
    let mut data = Vec::new();
    let mut line = Vec::new();
    loop {
        line.clear();
        let is_end = reader.read_until(b'\n', &mut line)? == 0;
        let text = line.strip_suffix(b"\n").unwrap_or(&line);
        let text = text.strip_suffix(b"\r").unwrap_or(text);
        if text.is_empty() && !data.is_empty() {
            return Ok(Some(data));
        }
        if is_end {
            return Ok(None);
        }
        if let Some(rest) = text.strip_prefix(b"data:") {
            if !data.is_empty() {
                data.push(b'\n');
            }
            data.extend_from_slice(rest.strip_prefix(b" ").unwrap_or(rest));
        }
    }
}

/// An error that comes instead of the next piece. Before a stream it would be an HTTP status.
fn problem(event: &Value) -> Option<Broken> {
    let error = &event["error"];
    if event["type"] != "error" && error.is_null() {
        return None;
    }
    let text = [&error["message"], error, &event["message"]].into_iter().find_map(Value::as_str);
    let is_passing = is_passing(error) || is_passing(event);
    Some(Broken::Server { text: text.unwrap_or("it gave no reason").into(), is_passing })
}

/// Whether the same question can work a moment later.
fn is_passing(error: &Value) -> bool {
    [&error["type"], &error["code"]].into_iter().any(|kind| {
        let name = kind.as_str().unwrap_or_default();
        let words = ["overloaded", "rate_limit", "too_many_requests", "server_error", "api_error"];
        words.iter().any(|word| name.contains(word))
            || kind.as_u64().is_some_and(|status| status == 429 || status >= 500)
    }) || error["message"].as_str().is_some_and(|text| text.contains("rate limit"))
}

/// Adds a piece to a text in the JSON, which may not be there yet.
fn append(place: &mut Value, piece: &str) {
    match place {
        Value::String(text) => text.push_str(piece),
        _ => *place = piece.into(),
    }
}
