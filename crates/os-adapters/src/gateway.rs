//! The gateway: every question to a language model goes through here. It speaks to Anthropic, OpenAI,
//! Gemini, or any server with the OpenAI chat format, such as Ollama on your own computer. It counts
//! what each call costs, and it is the only part of the OS that reads a key.
//!
//! - `provider`: the providers, their models, and what they have in common.
//! - `anthropic`, `responses`, `chat`: the three JSON formats, as pure functions.
//! - `conversation`: what was said in the current task, and the tool calls in it.
//! - `bouncer`: the short question about one event.
//! - `transport`: sends a request, and tries again when the server is busy. `failure` says when.
//! - `stream`: reads an answer while it arrives, and tells what is new.
//! - `prices`: what the tokens cost.

use std::fmt;
use std::sync::Arc;
use std::time::{Duration, Instant};

use os_core::{
    AgentRequest, BouncerDecision, Brain, CallStatus, EventRecord, OsError, Progress, Tier,
    ToolCall, ToolResult, Usage,
};
use serde_json::{Value, json};

mod anthropic;
mod bouncer;
mod chat;
mod conversation;
mod failure;
mod prices;
mod provider;
mod responses;
mod stream;
mod transport;

use conversation::Conversation;
use failure::Failure;
pub use prices::PRICES_CHECKED;
pub use provider::Provider;
use provider::{Answer, Tokens};
use stream::Listener;
use transport::Transport;

use crate::http::is_this_computer;

/// How often one answer may be asked again because its tool calls can't be read.
const MAX_CORRECTIONS: usize = 2;

/// A hint that comes later than this is of no use to anybody.
const BOUNCER_TIMEOUT: Duration = Duration::from_secs(30);

/// Gets the key for the provider, or `None` when it needs none. It is called before each question, on
/// a background thread, because a keyring may ask the person to unlock it.
pub type ReadKey = Arc<dyn Fn() -> Result<Option<String>, OsError> + Send + Sync>;

/// Which model to ask, and what to tell it. Start from [`GatewayConfig::new`], and set at least the
/// prompts and the tools.
#[derive(Clone)]
pub struct GatewayConfig {
    pub provider: Provider,
    /// `https://api.anthropic.com`, or for example `http://localhost:11434/v1` for Ollama.
    pub base_url: String,
    pub key: ReadKey,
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

impl GatewayConfig {
    /// The provider at its usual address with its default models. An own server has none, so there
    /// both models are empty.
    pub fn new(provider: Provider, key: ReadKey) -> Self {
        let (architect, bouncer) = provider.default_models().unwrap_or_default();
        GatewayConfig {
            provider,
            base_url: provider.base_url().into(),
            key,
            architect_model: architect.into(),
            bouncer_model: bouncer.into(),
            system_prompt: String::new(),
            bouncer_prompt: String::new(),
            tools: json!([]),
            max_tokens: 16_000,
            timeout: Duration::from_secs(10 * 60),
            render: render_as_json,
        }
    }
}

/// Has no key to show.
impl fmt::Debug for GatewayConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("GatewayConfig")
            .field("provider", &self.provider)
            .field("base_url", &self.base_url)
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
        "fields": request.fields,
    })
    .to_string()
}

/// The connection to one provider.
pub struct Gateway {
    config: GatewayConfig,
    transport: Transport,
    /// The task that waits for the results of its tool calls.
    conversation: Option<Conversation>,
    /// The calls that nobody has asked about yet.
    usage: Vec<Usage>,
}

impl Gateway {
    pub fn new(config: GatewayConfig) -> Self {
        let transport = Transport::new(&config);
        Gateway { config, transport, conversation: None, usage: Vec::new() }
    }

    /// Sends one question and writes down what it cost. Nobody watches the bouncer, so its short
    /// answers come in one piece.
    fn ask(
        &mut self,
        tier: Tier,
        model: &str,
        body: &Value,
        tell: &mut dyn FnMut(Progress),
    ) -> Result<Answer, OsError> {
        let key = (self.config.key)()?;
        let key = key.as_deref().filter(|key| !key.is_empty());
        let timeout = self.config.timeout;
        let mut listener = Listener::new(tell);
        let start = Instant::now();
        let response = match tier {
            Tier::Architect => self.transport.post(key, body, timeout, &mut listener),
            Tier::Bouncer => {
                self.transport.post_once(key, body, timeout.min(BOUNCER_TIMEOUT), None)
            }
        };
        let since_start = |at: Instant| at.duration_since(start).as_millis() as u64;
        let latency_ms = since_start(Instant::now());
        let provider = self.config.provider;
        let answer = match &response {
            Ok(response) => provider.read_answer(response),
            Err(failure) => Err(OsError::Brain(failure.text.clone())),
        };
        let tokens = match &response {
            Ok(response) => provider.read_tokens(response, model),
            Err(_) => vec![Tokens { model: model.into(), ..Tokens::default() }],
        };
        let cost = match &response {
            Ok(_) => tokens.iter().map(|tokens| self.cost(tokens)).sum(),
            Err(Failure { maybe_billed, .. }) => (!maybe_billed).then_some(0.0),
        };
        let sum = |count: fn(&Tokens) -> u64| tokens.iter().map(count).sum();
        self.usage.push(Usage {
            tier,
            provider: provider.id().into(),
            model: tokens.last().map_or(model, |tokens| &tokens.model).into(),
            input_tokens: sum(|tokens| tokens.input),
            cached_tokens: sum(|tokens| tokens.cached),
            cache_write_tokens: sum(|tokens| tokens.cache_write),
            output_tokens: sum(|tokens| tokens.output),
            cost_usd: cost,
            first_token_ms: listener.first.map(since_start),
            latency_ms,
            status: if answer.is_ok() { CallStatus::Ok } else { CallStatus::Error },
        });
        answer
    }

    /// A model on this computer costs nothing, at least nobody sends a bill for it.
    fn cost(&self, tokens: &Tokens) -> Option<f64> {
        if is_this_computer(&self.config.base_url) {
            return Some(0.0);
        }
        prices::estimate(self.config.provider, tokens)
    }

    fn ask_bouncer(
        &mut self,
        event: &EventRecord,
        state: &Value,
    ) -> Result<BouncerDecision, OsError> {
        let question = bouncer::question(event, state);
        let body = self.config.provider.bouncer_body(&self.config, &question);
        let model = self.config.bouncer_model.clone();
        bouncer::read_decision(&self.ask(Tier::Bouncer, &model, &body, &mut |_| {})?.text)
    }
}

impl Brain for Gateway {
    fn name(&self) -> String {
        self.config.architect_model.clone()
    }

    fn another(&self) -> Option<Box<dyn Brain>> {
        Some(Box::new(Gateway::new(self.config.clone())))
    }

    fn take_usage(&mut self) -> Vec<Usage> {
        std::mem::take(&mut self.usage)
    }

    fn check(&mut self) -> Result<(), OsError> {
        let key = (self.config.key)()?;
        let key = key.as_deref().filter(|key| !key.is_empty());
        self.transport.check(key, &self.config.architect_model)?;
        // An own server is only asked whether it is there.
        if self.config.provider != Provider::OwnServer {
            self.transport.check(key, &self.config.bouncer_model)?;
        }
        Ok(())
    }

    fn classify_event(&mut self, event: &EventRecord, state: &Value) -> BouncerDecision {
        self.ask_bouncer(event, state).unwrap_or(BouncerDecision::Ignore)
    }

    /// A tool call that can't be read goes straight back to the model with an explanation, so
    /// the rest of the OS only sees good ones.
    fn reason(
        &mut self,
        request: &AgentRequest,
        tell: &mut dyn FnMut(Progress),
    ) -> Result<Vec<ToolCall>, OsError> {
        let provider = self.config.provider;
        let model = match request.small_model {
            true => self.config.bouncer_model.clone(),
            false => self.config.architect_model.clone(),
        };
        let resumed = self.conversation.take().and_then(|it| it.resume(provider, &model, request));
        let mut messages = match resumed {
            Some(messages) => messages,
            None => conversation::from_history(provider, request, (self.config.render)(request))?,
        };

        let mut problem = String::new();
        for _ in 0..=MAX_CORRECTIONS {
            let body = provider.architect_body(&self.config, &model, &messages);
            let answer = self.ask(Tier::Architect, &model, &body, tell)?;
            messages.extend(answer.messages);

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
                    model,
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
pub(crate) mod tests;
