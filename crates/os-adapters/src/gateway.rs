//! The gateway: every question to a language model goes through here. It speaks to Anthropic, OpenAI,
//! Azure, Gemini, or any server with the OpenAI chat format, such as Ollama on your own computer. It counts
//! what each call costs, and it is the only part of the OS that reads a key.
//!
//! - `provider`: the providers, their models, and what they have in common.
//! - `anthropic`, `responses`, `chat`: the three JSON formats, as pure functions.
//! - `conversation`: what was said in the current task, and the tool calls in it.
//! - `pictures`: those in the results of tools, for models that can see.
//! - `quick`: the questions without tools.
//! - `transport`: sends a request, and tries again when the server is busy. `failure` says when.
//! - `stream`: reads an answer while it arrives, and tells what is new.
//! - `prices`: what the tokens cost.

use std::time::{Duration, Instant};

use os_core::agent::with_reply;
use os_core::{
    AgentRequest, Brain, CallStatus, OsError, PictureForModel, Progress, Quick, QuickAnswer, Tier,
    ToolCall, ToolResult, Usage,
};
use serde_json::Value;

mod anthropic;
mod chat;
mod config;
mod conversation;
mod failure;
mod pictures;
mod prices;
mod provider;
mod quick;
mod responses;
mod stream;
mod transport;

pub use config::{GatewayConfig, ReadKey};
use conversation::Conversation;
pub use prices::PRICES_CHECKED;
pub(crate) use prices::estimate;
use provider::Answer;
pub use provider::Provider;
pub(crate) use provider::Tokens;
use quick::Question;
use stream::Listener;
use transport::Transport;

use crate::http::is_this_computer;

/// How often one answer may be asked again because its tool calls can't be read.
const MAX_CORRECTIONS: usize = 2;

/// Nobody waits longer than this for a quick answer.
const QUICK_TIMEOUT: Duration = Duration::from_secs(60);

/// The connection to one provider.
pub struct Gateway {
    config: GatewayConfig,
    transport: Transport,
    /// The task that waits for the results of its tool calls.
    conversation: Option<Conversation>,
    /// The server refused a picture. From then on its model gets words instead.
    is_blind: bool,
    /// The calls that nobody has asked about yet.
    usage: Vec<Usage>,
}

impl Gateway {
    pub fn new(config: GatewayConfig) -> Self {
        let transport = Transport::new(&config);
        Gateway { config, transport, conversation: None, is_blind: false, usage: Vec::new() }
    }

    /// Sends one question and writes down what it cost. A quick answer is no use before
    /// all of it is there, so it comes in one piece.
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
            Tier::Bouncer => self.transport.post_once(key, body, timeout.min(QUICK_TIMEOUT), None),
        };
        let since_start = |at: Instant| at.duration_since(start).as_millis() as u64;
        let latency_ms = since_start(Instant::now());
        let provider = self.config.provider;
        let (answer, tokens, cost): (_, _, Option<f64>) = match &response {
            Ok(response) => {
                let tokens = provider.read_tokens(response, model);
                let cost = tokens.iter().map(|tokens| self.cost(tokens)).sum();
                (provider.read_answer(response), tokens, cost)
            }
            Err(failure) => {
                let tokens = vec![Tokens { model: model.into(), ..Tokens::default() }];
                // Nothing to pay only when the server surely did no work.
                let cost = if failure.maybe_billed { None } else { Some(0.0) };
                (Err(OsError::Brain(failure.text.clone())), tokens, cost)
            }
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
        // Without a list of its models, a server is only asked whether it is there and takes the key.
        if self.config.provider.knows_models(&self.config.base_url) {
            self.transport.check(key, &self.config.bouncer_model)?;
        }
        Ok(())
    }

    fn quick(
        &mut self,
        about: Quick,
        state: &Value,
        pictures: &[PictureForModel],
    ) -> Result<QuickAnswer, OsError> {
        let question = Question::new(&self.config, about, state, pictures);
        let body = self.config.provider.quick_body(&self.config, &question);
        let model = question.model.to_string();
        quick::read(about, &self.ask(Tier::Bouncer, &model, &body, &mut |_| {})?.text)
    }

    /// A tool call that can't be read goes straight back to the model with an explanation, so
    /// the rest of the OS only sees good ones.
    fn reason(
        &mut self,
        request: &AgentRequest,
        tell: &mut dyn FnMut(Progress),
    ) -> Result<Vec<ToolCall>, OsError> {
        let provider = self.config.provider;
        let (model, effort) = self.config.worker(request.small_model);
        let (model, effort) = (model.to_string(), effort.map(String::from));
        let resumed = self.conversation.take().and_then(|it| it.resume(provider, &model, request));
        let mut messages = match resumed {
            Some(messages) => messages,
            None => conversation::from_history(provider, request, (self.config.render)(request))?,
        };

        let mut problem = String::new();
        for _ in 0..=MAX_CORRECTIONS {
            if self.is_blind {
                pictures::take_out(provider, &mut messages);
            }
            let effort = effort.as_deref();
            let body = provider.architect_body(&self.config, &model, effort, &messages);
            let answer = match self.ask(Tier::Architect, &model, &body, tell) {
                Err(OsError::Brain(problem))
                    if pictures::is_refused(&problem)
                        && pictures::take_out(provider, &mut messages) =>
                {
                    self.is_blind = true;
                    let body = provider.architect_body(&self.config, &model, effort, &messages);
                    self.ask(Tier::Architect, &model, &body, tell)?
                }
                answer => answer?,
            };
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
                let inputs: Vec<Value> = answer.calls.into_iter().map(|call| call.input).collect();
                calls = with_reply(calls, &inputs);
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
