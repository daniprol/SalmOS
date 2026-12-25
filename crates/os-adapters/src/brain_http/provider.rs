//! The two providers. Each has the same few functions in its own file.

use os_core::{OsError, ToolResult};
use serde_json::Value;

use super::conversation::Call;
use super::{HttpBrainConfig, anthropic, openai};

/// Who answers the questions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Provider {
    /// The Anthropic Messages API: `{base_url}/v1/messages`.
    Anthropic,
    /// OpenAI, Ollama, LM Studio and many others: `{base_url}/chat/completions`.
    OpenAiCompatible,
}

/// What a model answered.
#[derive(Debug, PartialEq)]
pub(super) struct Answer {
    /// The whole answer, to send back in the next request.
    pub message: Value,
    pub calls: Vec<Call>,
    pub text: String,
}

impl Provider {
    pub(super) fn url(self, base_url: &str) -> String {
        let path = match self {
            Provider::Anthropic => "/v1/messages",
            Provider::OpenAiCompatible => "/chat/completions",
        };
        format!("{}{path}", base_url.trim_end_matches('/'))
    }

    pub(super) fn headers(self, api_key: Option<&str>) -> Vec<(&'static str, String)> {
        match self {
            Provider::Anthropic => anthropic::headers(api_key),
            Provider::OpenAiCompatible => openai::headers(api_key),
        }
    }

    pub(super) fn architect_body(self, config: &HttpBrainConfig, messages: &[Value]) -> Value {
        match self {
            Provider::Anthropic => anthropic::architect_body(config, messages),
            Provider::OpenAiCompatible => openai::architect_body(config, messages),
        }
    }

    pub(super) fn bouncer_body(self, config: &HttpBrainConfig, question: &str) -> Value {
        match self {
            Provider::Anthropic => anthropic::bouncer_body(config, question),
            Provider::OpenAiCompatible => openai::bouncer_body(config, question),
        }
    }

    /// Reads a complete answer. Refusals and answers that were cut off are errors.
    pub(super) fn read_answer(self, response: &Value) -> Result<Answer, OsError> {
        match self {
            Provider::Anthropic => anthropic::read_answer(response),
            Provider::OpenAiCompatible => openai::read_answer(response),
        }
    }

    /// The message in which the model made these calls.
    pub(super) fn call_message(self, calls: &[Call]) -> Value {
        match self {
            Provider::Anthropic => anthropic::call_message(calls),
            Provider::OpenAiCompatible => openai::call_message("", calls),
        }
    }

    /// The results of all calls of one message, each with the id of its call.
    pub(super) fn result_messages(self, results: &[(String, ToolResult)]) -> Vec<Value> {
        match self {
            Provider::Anthropic => anthropic::result_messages(results),
            Provider::OpenAiCompatible => openai::result_messages(results),
        }
    }
}

/// A result as the text that the model reads.
pub(super) fn result_text(result: &ToolResult) -> String {
    match &result.output {
        Value::String(text) => text.clone(),
        other => other.to_string(),
    }
}
