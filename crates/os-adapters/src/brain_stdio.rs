//! A brain that asks its questions as JSON lines, so that any program, agent or person can play
//! the model without an API key.
//!
//! ```text
//! SalmOS                                             whoever plays the model
//! {"id":1,"tier":"bouncer","event":{},"state":{}} ──►
//!                      ◄── {"id":1,"decision":"SHOW_GHOST_HINT","label":"Sum","msg_type":"sum"}
//! {"id":2,"tier":"architect","request":{}}        ──►
//!                      ◄── {"id":2,"tools":[{"tool":"inspect_ui"}]}   an empty list ends the task
//!                          {"id":2,"error":"I give up"}
//! ```

use std::io::Write;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

use os_core::{AgentRequest, BouncerDecision, Brain, EventRecord, OsError, ToolCall};
use serde::Serialize;
use serde_json::Value;

/// Asks questions on a writer and reads the answers from a channel.
///
/// The channel is there because the program also reads other commands from the same input. It
/// sends the lines for which [`is_answer`] is true to the brain.
pub struct StdioBrain {
    questions: Box<dyn Write + Send>,
    answers: Receiver<String>,
    last_id: u64,
    /// How long to wait for a bouncer answer. After that the event is ignored.
    pub bouncer_timeout: Duration,
    /// How long to wait for an architect answer. After that the task fails.
    pub architect_timeout: Duration,
}

#[derive(Serialize)]
struct BouncerQuestion<'a> {
    id: u64,
    tier: &'static str,
    event: &'a EventRecord,
    state: &'a Value,
}

#[derive(Serialize)]
struct ArchitectQuestion<'a> {
    id: u64,
    tier: &'static str,
    request: &'a AgentRequest,
}

/// Whether a line of input answers a question: a JSON object with an `id`.
pub fn is_answer(line: &str) -> bool {
    serde_json::from_str::<Value>(line).is_ok_and(|value| value.get("id").is_some())
}

impl StdioBrain {
    pub fn new(questions: Box<dyn Write + Send>, answers: Receiver<String>) -> Self {
        StdioBrain {
            questions,
            answers,
            last_id: 0,
            bouncer_timeout: Duration::from_secs(60),
            architect_timeout: Duration::from_secs(10 * 60),
        }
    }

    fn next_id(&mut self) -> u64 {
        self.last_id += 1;
        self.last_id
    }

    /// Writes one line in one go, so that it never mixes with other output.
    fn ask(&mut self, question: &impl Serialize) -> Result<(), OsError> {
        let mut line = serde_json::to_string(question)?;
        line.push('\n');
        self.questions
            .write_all(line.as_bytes())
            .and_then(|()| self.questions.flush())
            .map_err(|error| OsError::Brain(format!("can't write the question: {error}")))
    }

    /// Waits for the answer with this id. Skips late answers to earlier questions.
    fn wait_for(&self, id: u64, timeout: Duration) -> Result<Value, OsError> {
        let deadline = Instant::now() + timeout;
        loop {
            let time_left = deadline.saturating_duration_since(Instant::now());
            let line = self.answers.recv_timeout(time_left).map_err(|error| {
                OsError::Brain(match error {
                    RecvTimeoutError::Timeout => {
                        format!("no answer to question {id} after {} s", timeout.as_secs())
                    }
                    RecvTimeoutError::Disconnected => {
                        format!("the input closed before question {id} was answered")
                    }
                })
            })?;
            match serde_json::from_str::<Value>(&line) {
                Ok(answer) if answer["id"] == id => return Ok(answer),
                _ => {}
            }
        }
    }

    fn ask_bouncer(
        &mut self,
        event: &EventRecord,
        state: &Value,
    ) -> Result<BouncerDecision, OsError> {
        let id = self.next_id();
        self.ask(&BouncerQuestion { id, tier: "bouncer", event, state })?;
        Ok(serde_json::from_value(self.wait_for(id, self.bouncer_timeout)?)?)
    }
}

impl Brain for StdioBrain {
    fn classify_event(&mut self, event: &EventRecord, state: &Value) -> BouncerDecision {
        self.ask_bouncer(event, state).unwrap_or(BouncerDecision::Ignore)
    }

    fn reason(&mut self, request: &AgentRequest) -> Result<Vec<ToolCall>, OsError> {
        let id = self.next_id();
        self.ask(&ArchitectQuestion { id, tier: "architect", request })?;
        read_tools(id, &self.wait_for(id, self.architect_timeout)?)
    }
}

/// Reads the tool calls of an architect answer. The errors say what to correct.
fn read_tools(id: u64, answer: &Value) -> Result<Vec<ToolCall>, OsError> {
    if let Some(error) = answer.get("error") {
        let text = error.as_str().map_or_else(|| error.to_string(), str::to_string);
        return Err(OsError::Brain(text));
    }
    let Some(tools) = answer["tools"].as_array() else {
        return Err(OsError::Brain(format!(
            "answer {id} needs `tools`, a list that is empty when the task is done, or `error`"
        )));
    };
    tools
        .iter()
        .enumerate()
        .map(|(index, tool)| {
            serde_json::from_value(tool.clone()).map_err(|error| {
                OsError::Brain(format!("answer {id}, tool call {}: {error}", index + 1))
            })
        })
        .collect()
}

#[cfg(test)]
mod tests;
