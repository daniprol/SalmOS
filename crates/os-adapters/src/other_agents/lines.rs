//! The connection to a program that speaks the Agent Client Protocol (ACP): JSON-RPC, one message in each line. Its
//! messages and the calls of its tools come in one channel, in the order in which they happen.

use std::io::{BufRead, BufReader, Read, Write};
use std::sync::mpsc::Sender;
use std::thread;

use os_core::{OsError, ToolCall, ToolResult, tr};
use serde_json::{Value, json};
use tokio::sync::oneshot;

/// What happens while a program works.
pub enum Event {
    /// It sent this message.
    Said(Value),
    /// It wants to use a tool of SalmOS, and waits for the result.
    Called(ToolCall, oneshot::Sender<ToolResult>),
    /// Nothing more will come.
    Ended,
}

/// Where SalmOS writes to the program.
pub struct Lines {
    input: Box<dyn Write + Send>,
    last_id: u64,
}

impl Lines {
    /// Sends everything that the program says to `events`, from now on.
    pub fn open(
        input: Box<dyn Write + Send>,
        output: Box<dyn Read + Send>,
        events: Sender<Event>,
    ) -> Lines {
        thread::spawn(move || {
            for line in BufReader::new(output).lines() {
                let Ok(line) = line else { break };
                // A program can write a word of its own there, which is for nobody.
                let Ok(message) = serde_json::from_str(&line) else { continue };
                if events.send(Event::Said(message)).is_err() {
                    return;
                }
            }
            let _ = events.send(Event::Ended);
        });
        Lines { input, last_id: 0 }
    }

    /// Asks for something, and returns the number that the answer will have.
    pub fn ask(&mut self, method: &str, params: Value) -> Result<u64, OsError> {
        self.last_id += 1;
        let id = self.last_id;
        self.write(json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }))?;
        Ok(id)
    }

    /// Answers a question of the program.
    pub fn answer(&mut self, id: &Value, result: Value) -> Result<(), OsError> {
        self.write(json!({ "jsonrpc": "2.0", "id": id, "result": result }))
    }

    /// The program asked for something that SalmOS doesn't do for it.
    pub fn refuse(&mut self, id: &Value, method: &str) -> Result<(), OsError> {
        let error = json!({ "code": -32601, "message": format!("SalmOS has no `{method}`") });
        self.write(json!({ "jsonrpc": "2.0", "id": id, "error": error }))
    }

    fn write(&mut self, message: Value) -> Result<(), OsError> {
        let written = writeln!(self.input, "{message}").and_then(|()| self.input.flush());
        written.map_err(|_| OsError::Brain(tr("it ended").into()))
    }
}
