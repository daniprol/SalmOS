//! The Chrome DevTools Protocol over a pipe: JSON messages with a zero byte after each. We send
//! calls, and Chromium sends answers and events. All pages share the pipe, and each gets only its own
//! messages.

use std::collections::{HashMap, VecDeque};
use std::io::{BufRead, BufReader, Read, Write};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use os_core::{OsError, tr, tr_with};
use serde_json::{Value, json};

/// Who gets the messages of a page. It is nobody when Chromium has ended.
type Readers = Arc<Mutex<Option<HashMap<String, Sender<Value>>>>>;

/// What all pages use together. When nobody has it anymore, the pipe is closed.
struct Shared {
    output: Mutex<Box<dyn Write + Send>>,
    last_id: AtomicU64,
    readers: Readers,
}

/// The end of the pipe for one page.
pub struct Pipe {
    shared: Arc<Shared>,
    /// The name of Chromium for our connection to the page. It is empty for what is about no page.
    session: String,
    messages: Receiver<Value>,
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
        let readers: Readers = Arc::new(Mutex::new(Some(HashMap::new())));
        let known = readers.clone();
        thread::spawn(move || {
            let mut input = BufReader::new(input);
            let mut bytes = Vec::new();
            while let Ok(1..) = input.read_until(0, &mut bytes) {
                if let Ok(message) =
                    serde_json::from_slice(bytes.strip_suffix(&[0]).unwrap_or(&bytes))
                {
                    deliver(&known, message);
                }
                bytes.clear();
            }
            *lock(&known) = None;
        });
        let (output, last_id) = (Mutex::new(Box::new(output) as Box<_>), AtomicU64::new(0));
        Pipe::connected(Arc::new(Shared { output, last_id, readers }), String::new())
    }

    /// The same for the page of this session.
    pub fn of_page(&self, session: String) -> Self {
        Pipe::connected(self.shared.clone(), session)
    }

    fn connected(shared: Arc<Shared>, session: String) -> Self {
        let (sender, messages) = channel();
        if let Some(readers) = lock(&shared.readers).as_mut() {
            readers.insert(session.clone(), sender);
        }
        let (events, dialogs) = (VecDeque::new(), Vec::new());
        Pipe { shared, session, messages, events, dialogs }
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
        let id = self.shared.last_id.fetch_add(1, Ordering::Relaxed) + 1;
        let mut message = json!({ "id": id, "method": method, "params": params });
        if !self.session.is_empty() {
            message["sessionId"] = json!(self.session);
        }
        let bytes = format!("{message}\0");
        let mut output = lock(&self.shared.output);
        let written = output.write_all(bytes.as_bytes()).and_then(|()| output.flush());
        written.map(|()| id).map_err(|_| CallError::Closed)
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

impl Drop for Pipe {
    fn drop(&mut self) {
        if let Some(readers) = lock(&self.shared.readers).as_mut() {
            readers.remove(&self.session);
        }
    }
}

/// Gives a message to the page that it is for. A page that is gone gets no more, so whoever waits for
/// it notices that.
fn deliver(readers: &Readers, message: Value) {
    let mut readers = lock(readers);
    let Some(readers) = readers.as_mut() else { return };
    if message["method"] == "Target.detachedFromTarget" {
        readers.remove(message["params"]["sessionId"].as_str().unwrap_or_default());
    } else if let Some(reader) = readers.get(message["sessionId"].as_str().unwrap_or_default()) {
        // Nobody misses it when the page was closed just now.
        let _ = reader.send(message);
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}
