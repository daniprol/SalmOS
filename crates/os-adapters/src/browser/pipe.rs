//! The Chrome DevTools Protocol over a pipe: JSON messages with a zero byte after each. We send
//! calls, and Chromium sends answers and events.

use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Read, Write};
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::thread;
use std::time::{Duration, Instant};

use os_core::{OsError, tr, tr_with};
use serde_json::{Value, json};

pub struct Pipe {
    output: Box<dyn Write + Send>,
    messages: Receiver<Value>,
    last_id: u64,
    /// Our page. Every call is about it once it is set.
    pub session: Option<String>,
    events: VecDeque<Event>,
    /// What the page said in dialogs. They are closed right away, because they stop the page.
    pub dialogs: Vec<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Event {
    pub method: String,
    pub params: Value,
}

/// Why a call has no result.
#[derive(Debug, Clone, PartialEq)]
pub enum CallError {
    /// Chromium said no, for example because the page is gone.
    Refused(String),
    TimedOut,
    /// Chromium has ended.
    Closed,
}

impl From<CallError> for OsError {
    fn from(error: CallError) -> Self {
        OsError::Web(match error {
            CallError::Refused(reason) => {
                tr_with("The browser could not do it: {reason}", &[("reason", &reason)])
            }
            CallError::TimedOut => tr("The page does not answer").into(),
            CallError::Closed => tr("The browser has stopped. Open the page again").into(),
        })
    }
}

impl Pipe {
    pub fn new(output: impl Write + Send + 'static, input: impl Read + Send + 'static) -> Self {
        let (sender, messages) = channel();
        thread::spawn(move || {
            let mut input = BufReader::new(input);
            let mut bytes = Vec::new();
            while let Ok(1..) = input.read_until(0, &mut bytes) {
                let message = serde_json::from_slice(bytes.strip_suffix(&[0]).unwrap_or(&bytes));
                if message.is_ok_and(|message| sender.send(message).is_err()) {
                    break;
                }
                bytes.clear();
            }
        });
        let output = Box::new(output);
        let (events, dialogs) = (VecDeque::new(), Vec::new());
        Pipe { output, messages, last_id: 0, session: None, events, dialogs }
    }

    /// Calls a method and waits for its result. Events that arrive meanwhile wait in a queue.
    pub fn call(
        &mut self,
        method: &str,
        params: Value,
        timeout: Duration,
    ) -> Result<Value, CallError> {
        self.call_until(method, params, timeout, |_| false)
    }

    /// The same, but gives up when an event comes after which there will be no result.
    pub fn call_until(
        &mut self,
        method: &str,
        params: Value,
        timeout: Duration,
        is_over: impl Fn(&Event) -> bool,
    ) -> Result<Value, CallError> {
        let id = self.send(method, params)?;
        let deadline = Instant::now() + timeout;
        loop {
            let mut message = self.receive(deadline)?;
            if message["id"] == id {
                return match message["error"]["message"].as_str() {
                    Some(reason) => Err(CallError::Refused(reason.into())),
                    None => Ok(message["result"].take()),
                };
            }
            let known = self.events.len();
            self.keep_event(message)?;
            if self.events.iter().skip(known).any(&is_over) {
                return Err(CallError::Refused("too late".into()));
            }
        }
    }

    /// Calls a method whose result nobody needs.
    pub fn tell(&mut self, method: &str, params: Value) -> Result<(), CallError> {
        self.send(method, params).map(drop)
    }

    /// The next event. `TimedOut` when there is none until `deadline`.
    pub fn next_event(&mut self, deadline: Instant) -> Result<Event, CallError> {
        while self.events.is_empty() {
            let message = self.receive(deadline)?;
            self.keep_event(message)?;
        }
        self.events.pop_front().ok_or(CallError::TimedOut)
    }

    fn send(&mut self, method: &str, params: Value) -> Result<u64, CallError> {
        self.last_id += 1;
        let mut message = json!({ "id": self.last_id, "method": method, "params": params });
        if let Some(session) = &self.session {
            message["sessionId"] = json!(session);
        }
        let bytes = format!("{message}\0");
        let written = self.output.write_all(bytes.as_bytes()).and_then(|()| self.output.flush());
        written.map(|()| self.last_id).map_err(|_| CallError::Closed)
    }

    fn receive(&self, deadline: Instant) -> Result<Value, CallError> {
        let time_left = deadline.saturating_duration_since(Instant::now());
        self.messages.recv_timeout(time_left).map_err(|error| match error {
            RecvTimeoutError::Timeout => CallError::TimedOut,
            RecvTimeoutError::Disconnected => CallError::Closed,
        })
    }

    /// Answers to earlier calls that took too long are dropped.
    fn keep_event(&mut self, mut message: Value) -> Result<(), CallError> {
        let Some(method) = message["method"].as_str().map(String::from) else { return Ok(()) };
        let params = message["params"].take();
        if method == "Page.javascriptDialogOpening" {
            // Leaving a page is fine, but nobody has agreed to anything else that it asks.
            let agrees = matches!(params["type"].as_str(), Some("alert" | "beforeunload"));
            self.send("Page.handleJavaScriptDialog", json!({ "accept": agrees }))?;
            if params["type"] != "beforeunload" {
                self.dialogs.push(params["message"].as_str().unwrap_or_default().into());
            }
        } else {
            self.events.push_back(Event { method, params });
        }
        Ok(())
    }
}
