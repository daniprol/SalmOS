//! What was said in one task, in the JSON of the provider.
//!
//! `AgentRequest` has the tool calls and their results, but not the thinking of the model. So the
//! brain keeps the real answers while it waits for the results, and only adds to the end: the
//! provider rejects thinking whose earlier messages changed, and unchanged messages are cheap
//! because they are cached. When there is nothing to continue, for example after a restart, the
//! conversation is written again from the history. That works too, without the thinking.

use os_core::{AgentRequest, OsError, ToolCall};
use serde_json::{Value, json};

use super::provider::Provider;

/// A tool call as the provider sends it.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Call {
    pub id: String,
    pub name: String,
    pub input: Value,
    /// What the provider wants back with the call. Only Gemini uses it.
    pub extra: Option<Value>,
}

impl Call {
    pub fn new(id: String, name: String, input: Value) -> Self {
        Call { id, name, input, extra: None }
    }

    fn from_tool_call(id: String, call: &ToolCall) -> Result<Self, OsError> {
        let mut input = serde_json::to_value(call)?;
        let name = input.as_object_mut().and_then(|fields| fields.remove("tool"));
        let name = name.as_ref().and_then(Value::as_str).unwrap_or_default().to_string();
        Ok(Call::new(id, name, input))
    }

    /// The input as the text that OpenAI and Gemini use. Servers read it again, and some fail on
    /// anything but an object.
    pub fn arguments(&self) -> String {
        if self.input.is_object() { self.input.to_string() } else { "{}".into() }
    }

    /// The error is written for the model.
    pub fn to_tool_call(&self) -> Result<ToolCall, String> {
        let Some(mut fields) = self.input.as_object().cloned() else {
            return Err(format!("The input of `{}` must be a JSON object.", self.name));
        };
        fields.insert("tool".into(), json!(self.name));
        serde_json::from_value(Value::Object(fields))
            .map_err(|error| format!("Invalid call of `{}`: {error}", self.name))
    }
}

/// A task that waits for the results of its latest tool calls.
pub(super) struct Conversation {
    pub task_id: String,
    /// Only the same model can read its thinking.
    pub model: String,
    pub messages: Vec<Value>,
    /// How many entries of the request's history `messages` already has.
    pub known_history: usize,
    /// The calls without a result, with the ids that the provider gave them.
    pub waiting: Vec<(String, ToolCall)>,
}

impl Conversation {
    /// The messages with the new results at the end. `None` when the request does not bring
    /// exactly the results that this conversation waits for.
    pub fn resume(
        mut self,
        provider: Provider,
        model: &str,
        request: &AgentRequest,
    ) -> Option<Vec<Value>> {
        let mut new = request.history.get(self.known_history..)?;
        // The provider knows nothing of a reply that was in the field of another call.
        if let Some(((ToolCall::Reply { .. }, _), others)) = new.split_last()
            && others.len() == self.waiting.len()
        {
            new = others;
        }
        let is_same = self.task_id == request.task_id && self.model == model;
        if !is_same || new.len() != self.waiting.len() {
            return None;
        }
        let mut results = Vec::new();
        for ((id, waiting), (call, result)) in self.waiting.into_iter().zip(new) {
            if waiting != *call {
                return None;
            }
            results.push((id, result.clone()));
        }
        self.messages.extend(provider.result_messages(&results));
        Some(self.messages)
    }
}

/// Writes a conversation from the request alone. `opening` is its first message.
pub(super) fn from_history(
    provider: Provider,
    request: &AgentRequest,
    opening: String,
) -> Result<Vec<Value>, OsError> {
    let mut messages = vec![json!({ "role": "user", "content": opening })];
    for (index, (call, result)) in request.history.iter().enumerate() {
        let id = format!("call_{index}");
        messages.extend(provider.call_messages(&[Call::from_tool_call(id.clone(), call)?]));
        messages.extend(provider.result_messages(&[(id, result.clone())]));
    }
    Ok(messages)
}

/// Arguments that are JSON inside a string. Invalid JSON stays a string, which no tool accepts.
pub(super) fn read_arguments(arguments: &Value) -> Value {
    arguments
        .as_str()
        .and_then(|text| serde_json::from_str(text).ok())
        .unwrap_or_else(|| arguments.clone())
}
