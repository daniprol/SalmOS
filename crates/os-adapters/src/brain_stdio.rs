//! A brain that asks its questions as JSON lines, so that any program, agent or person can play
//! the model without an API key.
//!
//! ```text
//! SalmOS                                             whoever plays the model
//! {"id":1,"tier":"ideas","about":"window","state":{}} ──►
//!                      ◄── {"id":1,"ideas":[{"label":"Sum","msg_type":"sum"}]}   the list can be empty
//! {"id":5,"tier":"changes","about":"go_on","state":{}} ──►
//!                      ◄── {"id":5,"lines":[{"line":2,"old":"a","new":["b"]}],"entries":[],"note":"","cant":""}
//! {"id":7,"tier":"cells","about":"fill","state":{}} ──►
//!                      ◄── {"id":7,"cells":[{"row":5,"text":["Food"]}],"note":"","cant":""}
//! {"id":2,"tier":"architect","request":{}}        ──►
//!                      ◄── {"id":2,"tools":[{"tool":"inspect_ui"}]}   an empty list ends the task
//!                          {"id":2,"error":"I give up"}
//! {"id":2,"error":"this is not JSON"}             ──►   only after an answer that is no use
//! ```

use std::io::Write;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

use os_core::agent::with_reply;
use os_core::{
    AgentRequest, Brain, Form, OsError, PictureForModel, Progress, Quick, QuickAnswer, ToolCall,
};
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
    /// How long to wait for the answer to a question without tools.
    pub quick_timeout: Duration,
    /// How long to wait for an architect answer. After that the task fails.
    pub architect_timeout: Duration,
}

#[derive(Serialize)]
struct QuickQuestion<'a> {
    id: u64,
    tier: &'static str,
    about: Quick,
    state: &'a Value,
    #[serde(skip_serializing_if = "<[_]>::is_empty")]
    pictures: &'a [PictureForModel],
}

#[derive(Serialize)]
struct ArchitectQuestion<'a> {
    id: u64,
    tier: &'static str,
    request: &'a AgentRequest,
}

/// Says why an answer can't be used. The question stays open.
#[derive(Serialize)]
struct Correction {
    id: u64,
    error: String,
}

/// Whether a line of input is an answer or the start of one. No command looks like that.
pub fn is_answer(line: &str) -> bool {
    line.trim_start().starts_with('{')
}

/// Whether the rest of this answer is still to come. Models like to write JSON over many lines.
pub fn is_unfinished(answer: &str) -> bool {
    serde_json::from_str::<Value>(answer).is_err_and(|error| error.is_eof())
}

impl StdioBrain {
    pub fn new(questions: Box<dyn Write + Send>, answers: Receiver<String>) -> Self {
        StdioBrain {
            questions,
            answers,
            last_id: 0,
            quick_timeout: Duration::from_secs(60),
            architect_timeout: Duration::from_secs(10 * 60),
        }
    }

    fn next_id(&mut self) -> u64 {
        self.last_id += 1;
        self.last_id
    }

    /// Writes one line in one go, so that it never mixes with other output.
    fn write(&mut self, message: &impl Serialize) -> Result<(), OsError> {
        let mut line = serde_json::to_string(message)?;
        line.push('\n');
        self.questions
            .write_all(line.as_bytes())
            .and_then(|()| self.questions.flush())
            .map_err(|error| OsError::Brain(format!("can't write to the model: {error}")))
    }

    /// Waits for an answer that `read` understands. After any other, the model hears what is
    /// wrong and can answer again.
    fn wait_for<T>(
        &mut self,
        id: u64,
        timeout: Duration,
        read: impl Fn(&Value) -> Result<T, String>,
    ) -> Result<T, OsError> {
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
            let answer = serde_json::from_str::<Value>(&line);
            let problem = match &answer {
                Err(error) => format!("this is not JSON: {error}"),
                // A late answer to an earlier question.
                Ok(answer) if answer["id"].as_u64().is_some_and(|other| other < id) => continue,
                Ok(answer) if answer["id"] != id => format!("the `id` must be {id}"),
                Ok(answer) => match read(answer) {
                    Ok(result) => return Ok(result),
                    Err(problem) => problem,
                },
            };
            self.write(&Correction { id, error: format!("{problem}. Send the answer again") })?;
        }
    }
}

impl Brain for StdioBrain {
    fn name(&self) -> String {
        "a program on this computer".into()
    }

    fn quick(
        &mut self,
        about: Quick,
        state: &Value,
        pictures: &[PictureForModel],
    ) -> Result<QuickAnswer, OsError> {
        let id = self.next_id();
        let tier = match about.form() {
            Form::Ideas => "ideas",
            Form::Changes => "changes",
            Form::Cells => "cells",
        };
        self.write(&QuickQuestion { id, tier, about, state, pictures })?;
        self.wait_for(id, self.quick_timeout, |answer| match read_error(answer) {
            Some(reason) => Ok(Err(reason)),
            None => about.read(answer).map(Ok),
        })?
    }

    fn reason(
        &mut self,
        request: &AgentRequest,
        _tell: &mut dyn FnMut(Progress),
    ) -> Result<Vec<ToolCall>, OsError> {
        let id = self.next_id();
        self.write(&ArchitectQuestion { id, tier: "architect", request })?;
        self.wait_for(id, self.architect_timeout, |answer| match read_error(answer) {
            Some(reason) => Ok(Err(reason)),
            None => read_tools(answer).map(Ok),
        })?
    }
}

/// Why the model gives no answer, when it says so.
fn read_error(answer: &Value) -> Option<OsError> {
    let reason = answer.get("error")?;
    Some(OsError::Brain(reason.as_str().map_or_else(|| reason.to_string(), String::from)))
}

/// Reads the tool calls of an architect answer. The errors say what to correct.
fn read_tools(answer: &Value) -> Result<Vec<ToolCall>, String> {
    let Some(tools) = answer["tools"].as_array() else {
        return Err(
            "it needs `tools`, a list that is empty when the task is done, or `error`".into()
        );
    };
    let read = |(number, tool): (usize, &Value)| {
        serde_json::from_value(tool.clone()).map_err(|error| format!("tool call {number}: {error}"))
    };
    let calls: Result<Vec<ToolCall>, String> = (1..).zip(tools).map(read).collect();
    calls.map(|calls| with_reply(calls, tools))
}

#[cfg(test)]
mod tests;
