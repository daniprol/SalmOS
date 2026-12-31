//! The providers. Each JSON format has the same few functions in its own file.

use std::time::Duration;

use os_core::{OsError, Tier, ToolResult, to_translate};
use serde_json::{Value, json};
use ureq::http::Uri;

use super::conversation::Call;
use super::{GatewayConfig, Question, anthropic, chat, responses};

/// How the names of servers at Azure end.
const AZURE: [&str; 2] = [".openai.azure.com", ".services.ai.azure.com"];

/// Who answers the questions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Provider {
    /// The Anthropic Messages API: `{base_url}/v1/messages`.
    Anthropic,
    /// The OpenAI Responses API: `{base_url}/responses`, also at Azure. In their chat format, the
    /// current models can't think and use tools at the same time.
    OpenAi,
    /// Google's Gemini in the chat format of OpenAI, with a few differences.
    Gemini,
    /// Ollama, LM Studio and many others: `{base_url}/chat/completions`.
    OwnServer,
}

/// What a model answered.
#[derive(Debug, PartialEq)]
pub(super) struct Answer {
    /// The whole answer, to send back in the next request.
    pub messages: Vec<Value>,
    pub calls: Vec<Call>,
    pub text: String,
}

/// What one model read and wrote for one answer.
#[derive(Debug, Clone, PartialEq, Default)]
pub(super) struct Tokens {
    pub model: String,
    /// Everything the model read, also from the cache.
    pub input: u64,
    /// The part of `input` that came from the provider's cache.
    pub cached: u64,
    /// The part of `input` that was put in the cache.
    pub cache_write: u64,
    /// Everything the model wrote, also its thinking.
    pub output: u64,
}

impl Provider {
    pub const ALL: [Provider; 4] =
        [Provider::Anthropic, Provider::OpenAi, Provider::Gemini, Provider::OwnServer];

    /// The name in the settings and in the record of calls. A key has the same name.
    pub fn id(self) -> &'static str {
        match self {
            Provider::Anthropic => "anthropic",
            Provider::OpenAi => "openai",
            Provider::Gemini => "gemini",
            Provider::OwnServer => "own",
        }
    }

    pub fn from_id(id: &str) -> Option<Provider> {
        Provider::ALL.into_iter().find(|provider| provider.id() == id)
    }

    /// The name for people.
    pub fn name(self) -> &'static str {
        match self {
            Provider::Anthropic => "Claude (Anthropic)",
            Provider::OpenAi => "OpenAI",
            Provider::Gemini => "Gemini (Google)",
            Provider::OwnServer => to_translate("Your own server"),
        }
    }

    /// Where people get a key. An own server usually needs none.
    pub fn key_page(self) -> &'static str {
        match self {
            Provider::Anthropic => "platform.claude.com/settings/keys",
            Provider::OpenAi => "platform.openai.com/api-keys",
            Provider::Gemini => "aistudio.google.com/api-keys",
            Provider::OwnServer => "",
        }
    }

    /// Where the provider is. For an own server, the usual address of Ollama.
    pub fn base_url(self) -> &'static str {
        match self {
            Provider::Anthropic => "https://api.anthropic.com",
            Provider::OpenAi => "https://api.openai.com/v1",
            Provider::Gemini => "https://generativelanguage.googleapis.com/v1beta/openai",
            Provider::OwnServer => "http://localhost:11434/v1",
        }
    }

    /// Current models that work well here, the most capable first. Others can be used too.
    pub fn models(self) -> &'static [&'static str] {
        match self {
            Provider::Anthropic => {
                &["claude-fable-5-2", "claude-opus-5-6", "claude-sonnet-5-6", "claude-haiku-5-5"]
            }
            Provider::OpenAi => &["gpt-6.3-astra", "gpt-6.2-sol", "gpt-6.1-terra", "gpt-6-luna"],
            Provider::Gemini => {
                &["gemini-4-carbon", "gemini-4-neon", "gemini-4-hydrogen", "gemini-3.5-flash-lite"]
            }
            Provider::OwnServer => &[],
        }
    }

    /// The large and the small model for people who don't choose.
    pub fn default_models(self) -> Option<(&'static str, &'static str)> {
        match self {
            Provider::Anthropic => Some(("claude-opus-5-6", "claude-haiku-5-5")),
            Provider::OpenAi => Some(("gpt-6.2-sol", "gpt-6-luna")),
            Provider::Gemini => Some(("gemini-4-neon", "gemini-3.5-flash-lite")),
            Provider::OwnServer => None,
        }
    }

    /// How much a model can think, the least first. No model knows all of them, and the provider says
    /// so when one doesn't.
    pub fn efforts(self) -> &'static [&'static str] {
        match self {
            Provider::Anthropic => &["low", "medium", "high", "xhigh", "max"],
            Provider::Gemini => &["minimal", "low", "medium", "high", "xhigh"],
            Provider::OpenAi | Provider::OwnServer => {
                &["none", "minimal", "low", "medium", "high", "xhigh", "max"]
            }
        }
    }

    /// The effort for people who don't choose. `None` leaves it to the model.
    pub(super) fn usual_effort(self, tier: Tier) -> Option<&'static str> {
        match (self, tier) {
            (Provider::OwnServer, _) | (Provider::Gemini, Tier::Architect) => None,
            (Provider::Anthropic | Provider::OpenAi, Tier::Architect) => Some("medium"),
            (_, Tier::Bouncer) => Some("low"),
        }
    }

    /// Who is at an address that a person wrote. OpenAI and Azure have a server with the chat format
    /// too, but their models work better in the other one.
    pub fn of_address(address: &str) -> Provider {
        let uri = address.trim().parse::<Uri>().unwrap_or_default();
        let host = uri.host().unwrap_or_default().to_lowercase();
        let is_azure = AZURE.iter().any(|end| host.ends_with(end));
        if host == "api.openai.com" || (is_azure && uri.path().starts_with("/openai/v1")) {
            Provider::OpenAi
        } else {
            Provider::OwnServer
        }
    }

    /// Whether the server says if it has a model. An own server may have no list, and the list of Azure
    /// has all models of the world and not those that the person deployed.
    pub(super) fn knows_models(self, base_url: &str) -> bool {
        match self {
            Provider::OwnServer => false,
            Provider::OpenAi => base_url.trim_end_matches('/') == self.base_url(),
            Provider::Anthropic | Provider::Gemini => true,
        }
    }

    pub(super) fn url(self, base_url: &str) -> String {
        let path = match self {
            Provider::Anthropic => "/v1/messages",
            Provider::OpenAi => "/responses",
            Provider::Gemini | Provider::OwnServer => "/chat/completions",
        };
        join(base_url, path)
    }

    /// An address that costs nothing and answers only when the key is right. The big providers
    /// also say whether they have the model.
    pub(super) fn check_url(self, base_url: &str, model: &str) -> String {
        match self {
            Provider::Anthropic => join(base_url, &format!("/v1/models/{model}")),
            _ if !self.knows_models(base_url) => join(base_url, "/models"),
            _ => join(base_url, &format!("/models/{model}")),
        }
    }

    pub(super) fn headers(self, api_key: Option<&str>) -> Vec<(&'static str, String)> {
        match self {
            Provider::Anthropic => anthropic::headers(api_key),
            _ => chat::headers(api_key),
        }
    }

    pub(super) fn architect_body(
        self,
        config: &GatewayConfig,
        model: &str,
        effort: Option<&str>,
        messages: &[Value],
    ) -> Value {
        match self {
            Provider::Anthropic => anthropic::architect_body(config, model, effort, messages),
            Provider::OpenAi => responses::architect_body(config, model, effort, messages),
            _ => chat::architect_body(config, model, effort, messages),
        }
    }

    /// The same question, with the wish to get the answer piece by piece. The chat format counts the
    /// tokens of such an answer only when somebody asks for it.
    pub(super) fn streamed(self, body: &Value) -> Value {
        let mut body = body.clone();
        body["stream"] = json!(true);
        match self {
            Provider::Anthropic => anthropic::stream_inputs(&mut body),
            Provider::OpenAi => {}
            _ => body["stream_options"] = json!({ "include_usage": true }),
        }
        body
    }

    /// How long a good stream can be silent. Anthropic always sends signs of life. Others may think
    /// for minutes without one, or load the model first.
    pub(super) fn longest_silence(self) -> Option<Duration> {
        (self == Provider::Anthropic).then_some(Duration::from_secs(2 * 60))
    }

    pub(super) fn quick_body(self, config: &GatewayConfig, question: &Question) -> Value {
        match self {
            Provider::Anthropic => anthropic::quick_body(config, question),
            Provider::OpenAi => responses::quick_body(config, question),
            _ => chat::quick_body(config, question),
        }
    }

    /// Reads a complete answer. Refusals and answers that were cut off are errors.
    pub(super) fn read_answer(self, response: &Value) -> Result<Answer, OsError> {
        match self {
            Provider::Anthropic => anthropic::read_answer(response),
            Provider::OpenAi => responses::read_answer(response),
            _ => chat::read_answer(response),
        }
    }

    /// What the answer cost in tokens, once for each model that worked on it. This is also in
    /// refusals and in answers that were cut off, and those have to be paid too.
    pub(super) fn read_tokens(self, response: &Value, asked: &str) -> Vec<Tokens> {
        match self {
            Provider::Anthropic => anthropic::read_tokens(response, asked),
            Provider::OpenAi => vec![responses::read_tokens(response, asked)],
            _ => vec![chat::read_tokens(response, asked)],
        }
    }

    /// The messages in which the model made these calls, for a conversation that is written again.
    pub(super) fn call_messages(self, calls: &[Call]) -> Vec<Value> {
        match self {
            Provider::Anthropic => vec![anthropic::call_message(calls)],
            Provider::OpenAi => responses::call_messages(calls),
            Provider::Gemini => vec![chat::call_message("", &chat::without_signature(calls))],
            Provider::OwnServer => vec![chat::call_message("", calls)],
        }
    }

    /// The results of all calls of one message, each with the id of its call.
    pub(super) fn result_messages(self, results: &[(String, ToolResult)]) -> Vec<Value> {
        match self {
            Provider::Anthropic => anthropic::result_messages(results),
            Provider::OpenAi => responses::result_messages(results),
            _ => chat::result_messages(results),
        }
    }
}

fn join(base_url: &str, path: &str) -> String {
    format!("{}{path}", base_url.trim_end_matches('/'))
}

/// A result as the text that the model reads.
pub(super) fn result_text(result: &ToolResult) -> String {
    match &result.output {
        Value::String(text) => text.clone(),
        other => other.to_string(),
    }
}

/// A result for a format that has no field for failures.
pub(super) fn marked_text(result: &ToolResult) -> String {
    let text = result_text(result);
    if result.ok { text } else { format!("Error: {text}") }
}

/// A number of tokens in an answer. Zero when the server doesn't say.
pub(super) fn count(usage: &Value, pointer: &str) -> u64 {
    usage.pointer(pointer).and_then(Value::as_u64).unwrap_or_default()
}
