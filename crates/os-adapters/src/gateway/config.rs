//! Which model the gateway asks, and what it tells it.

use std::fmt;
use std::sync::Arc;
use std::time::Duration;

use os_core::{AgentRequest, OsError, Quick, Tier};
use serde_json::{Value, json};

use super::Provider;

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
    /// The large model, for requests and for most quick questions.
    pub architect_model: String,
    /// How much it thinks, one of [`Provider::efforts`]. Empty for [`Provider::usual_effort`].
    pub architect_effort: String,
    /// The small model, for letters and to save money.
    pub bouncer_model: String,
    /// Like `architect_effort`.
    pub bouncer_effort: String,
    /// What the architect always knows. Must not change during a task.
    pub system_prompt: String,
    /// What a model knows for a question without tools.
    pub quick_prompt: fn(Quick) -> String,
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
            architect_effort: String::new(),
            bouncer_model: bouncer.into(),
            bouncer_effort: String::new(),
            system_prompt: String::new(),
            quick_prompt: |_| String::new(),
            tools: json!([]),
            max_tokens: 16_000,
            timeout: Duration::from_secs(10 * 60),
            render: render_as_json,
        }
    }

    /// The model for a request, and how much it thinks. The small one works on some requests too.
    pub(super) fn worker(&self, is_small: bool) -> (&str, Option<&str>) {
        let (model, effort) = if is_small {
            (&self.bouncer_model, &self.bouncer_effort)
        } else {
            (&self.architect_model, &self.architect_effort)
        };
        let usual = self.provider.usual_effort(Tier::Architect);
        (model, Some(effort.as_str()).filter(|it| !it.is_empty()).or(usual))
    }

    /// The longest answer to a request. The two highest efforts can think for longer than the usual one.
    /// Nobody knows what fits into the model of an own server.
    pub(super) fn room(&self, effort: Option<&str>) -> u32 {
        match effort {
            Some("xhigh" | "max") if self.provider != Provider::OwnServer => self.max_tokens * 4,
            _ => self.max_tokens,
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
