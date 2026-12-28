//! Which model the gateway asks, and what it tells it.

use std::fmt;
use std::sync::Arc;
use std::time::Duration;

use os_core::{AgentRequest, OsError};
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
