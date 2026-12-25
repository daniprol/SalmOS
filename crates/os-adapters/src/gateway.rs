//! A brain that asks a language model over HTTP: the Anthropic Messages API, or any server that
//! speaks the OpenAI chat format, such as Ollama or LM Studio on your own computer.
//!
//! - `provider`: the two providers, and what they have in common.
//! - `anthropic`, `openai`: the JSON of each one, as pure functions.
//! - `conversation`: what was said in the current task, and the tool calls in it.
//! - `bouncer`: the short question about one event.
//! - `transport`: sends a request, and tries again when the server is busy.

use std::fmt;
use std::time::Duration;

use os_core::{AgentRequest, BouncerDecision, Brain, EventRecord, OsError, ToolCall, ToolResult};
use serde_json::{Value, json};

mod anthropic;
mod bouncer;
mod conversation;
mod openai;
mod provider;
mod transport;

use conversation::Conversation;
pub use provider::Provider;
use transport::Transport;

/// How often one answer may be asked again because its tool calls can't be read.
const MAX_CORRECTIONS: usize = 2;

/// A hint that comes later than this is of no use to anybody.
const BOUNCER_TIMEOUT: Duration = Duration::from_secs(30);

/// Which model to ask, and what to tell it. Start from [`HttpBrainConfig::default`], and set at
/// least the prompts, the tools and the key.
#[derive(Clone)]
pub struct HttpBrainConfig {
    pub provider: Provider,
    /// `https://api.anthropic.com`, or for example `http://localhost:11434/v1` for Ollama.
    pub base_url: String,
    /// Local servers usually need none.
    pub api_key: Option<String>,
    pub architect_model: String,
    pub bouncer_model: String,
    /// What the architect always knows. Must not change during a task.
    pub system_prompt: String,
    /// What the bouncer always knows.
    pub bouncer_prompt: String,
    /// A list of `{ name, description, input_schema }`, one for each kind of [`ToolCall`].
    pub tools: Value,
    /// The longest answer of the architect, including its thinking.
    pub max_tokens: u32,
    /// The longest wait for one answer.
    pub timeout: Duration,
    /// Turns a request, without its history, into the first message of the conversation.
    pub render: fn(&AgentRequest) -> String,
}

impl Default for HttpBrainConfig {
    fn default() -> Self {
        HttpBrainConfig {
            provider: Provider::Anthropic,
            base_url: "https://api.anthropic.com".into(),
            api_key: None,
            architect_model: "claude-opus-5-6".into(),
            bouncer_model: "claude-haiku-5-5".into(),
            system_prompt: String::new(),
            bouncer_prompt: String::new(),
            tools: json!([]),
            max_tokens: 16_000,
            timeout: Duration::from_secs(10 * 60),
            render: render_as_json,
        }
    }
}

/// Never shows the key.
impl fmt::Debug for HttpBrainConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("HttpBrainConfig")
            .field("provider", &self.provider)
            .field("base_url", &self.base_url)
            .field("api_key", &self.api_key.as_ref().map(|_| "(hidden)"))
            .field("architect_model", &self.architect_model)
            .field("bouncer_model", &self.bouncer_model)
            .finish_non_exhaustive()
    }
}

fn render_as_json(request: &AgentRequest) -> String {
    json!({
        "window_id": request.window_id,
        "prompt": request.prompt,
        "now": request.now,
        "target": request.target,
        "state": request.state,
        "ui_tree": request.ui_tree,
        "messages": request.messages,
    })
    .to_string()
}

/// A connection to a language model.
pub struct HttpBrain {
    config: HttpBrainConfig,
    transport: Transport,
    /// The task that waits for the results of its tool calls.
    conversation: Option<Conversation>,
}

impl HttpBrain {
    pub fn new(config: HttpBrainConfig) -> Self {
        let transport = Transport::new(&config);
        HttpBrain { config, transport, conversation: None }
    }

    fn ask_bouncer(&self, event: &EventRecord, state: &Value) -> Result<BouncerDecision, OsError> {
        let body =
            self.config.provider.bouncer_body(&self.config, &bouncer::question(event, state));
        let timeout = self.config.timeout.min(BOUNCER_TIMEOUT);
        let response = self.transport.post_once(&body, timeout)?;
        bouncer::read_decision(&self.config.provider.read_answer(&response)?.text)
    }
}

impl Brain for HttpBrain {
    fn name(&self) -> String {
        self.config.architect_model.clone()
    }

    fn classify_event(&mut self, event: &EventRecord, state: &Value) -> BouncerDecision {
        self.ask_bouncer(event, state).unwrap_or(BouncerDecision::Ignore)
    }

    /// A tool call that can't be read goes straight back to the model with an explanation, so
    /// the rest of the OS only sees good ones.
    fn reason(&mut self, request: &AgentRequest) -> Result<Vec<ToolCall>, OsError> {
        let provider = self.config.provider;
        let resumed = self.conversation.take().and_then(|it| it.resume(provider, request));
        let mut messages = match resumed {
            Some(messages) => messages,
            None => conversation::from_history(provider, request, (self.config.render)(request))?,
        };

        let mut problem = String::new();
        for _ in 0..=MAX_CORRECTIONS {
            let body = provider.architect_body(&self.config, &messages);
            let answer = provider.read_answer(&self.transport.post(&body, self.config.timeout)?)?;
            messages.push(answer.message);

            let ids = answer.calls.iter().map(|call| call.id.clone());
            let calls: Vec<_> = answer.calls.iter().map(|call| call.to_tool_call()).collect();
            if let Some(error) = calls.iter().find_map(|call| call.as_ref().err()) {
                problem = error.clone();
                let results: Vec<_> = ids.zip(calls.iter().map(correction)).collect();
                messages.extend(provider.result_messages(&results));
                continue;
            }

            let mut calls: Vec<ToolCall> = calls.into_iter().flatten().collect();
            let said = answer.text.trim();
            if calls.is_empty() && !said.is_empty() {
                // Some models talk instead of calling the tool for it.
                calls.push(ToolCall::Reply { text: said.into() });
            } else if !calls.is_empty() {
                self.conversation = Some(Conversation {
                    task_id: request.task_id.clone(),
                    messages,
                    known_history: request.history.len(),
                    waiting: ids.zip(calls.iter().cloned()).collect(),
                });
            }
            return Ok(calls);
        }
        Err(OsError::Brain(format!("the model keeps sending invalid tool calls: {problem}")))
    }
}

/// The result of a call that did not run because its answer has at least one invalid call.
fn correction(call: &Result<ToolCall, String>) -> ToolResult {
    match call {
        Ok(_) => ToolResult::error("Not run: another call in this answer is invalid. Send again."),
        Err(problem) => ToolResult::error(problem),
    }
}

#[cfg(test)]
mod tests;
