//! Tests of the gateway, with servers in this program in place of the providers.

use std::sync::Arc;

use os_core::{Actor, Message, Mode};
use serde_json::json;

use super::*;

mod effort;
mod provider_json;
mod round_trip;
pub(crate) mod server;
mod stream;
mod streaming;

fn config(provider: Provider) -> GatewayConfig {
    GatewayConfig {
        architect_model: "large".into(),
        bouncer_model: "small".into(),
        system_prompt: "You are SalmOS.".into(),
        bouncer_prompt: "Decide.".into(),
        tools: json!([{
            "name": "inspect_ui",
            "description": "Look at a window",
            "input_schema": { "type": "object", "properties": {} }
        }]),
        ..GatewayConfig::new(provider, Arc::new(|| Ok(Some("sk-secret".into()))))
    }
}

fn request(history: Vec<(ToolCall, ToolResult)>) -> AgentRequest {
    AgentRequest {
        people: Vec::new(),
        code: Vec::new(),
        desktop: json!(null),
        files: Vec::new(),
        task_id: "t1".into(),
        window_id: "notes".into(),
        prompt: "Add a counter".into(),
        now: String::new(),
        language: Default::default(),
        background: false,
        mode: Mode::default(),
        on_copy: None,
        target: None,
        small_model: false,
        input: None,
        copied: None,
        state: json!({ "text": "hi" }),
        ui_tree: json!({}),
        services: Vec::new(),
        messages: vec!["type".into()],
        fields: Default::default(),
        earlier: Vec::new(),
        history,
    }
}

fn event() -> EventRecord {
    let message = Message::new(Actor::Human, "notes", "type", json!({ "text": "TODO" }));
    EventRecord { seq: 1, at_ms: 5, message }
}

fn inspect(window_id: &str) -> ToolCall {
    ToolCall::InspectUi { window_id: Some(window_id.into()), code_lines: None }
}
