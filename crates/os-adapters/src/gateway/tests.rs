//! Tests of the gateway, with servers in this program in place of the providers.

use std::sync::Arc;

use os_core::Mode;
use serde_json::json;

use super::*;

mod effort;
mod pictures;
mod provider_json;
mod recorded;
mod round_trip;
pub(crate) mod server;
mod stream;
mod streaming;

fn config(provider: Provider) -> GatewayConfig {
    GatewayConfig {
        architect_model: "large".into(),
        bouncer_model: "small".into(),
        system_prompt: "You are SalmOS.".into(),
        quick_prompt: |_| "Suggest.".into(),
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
        work: Value::Null,
        happened: Value::Null,
        people: Vec::new(),
        code: Vec::new(),
        desktop: json!(null),
        files: Vec::new(),
        task_id: "t1".into(),
        window_id: "notes".into(),
        prompt: "Add a counter".into(),
        now: String::new(),
        language: Default::default(),
        about_person: String::new(),
        background: false,
        mode: Mode::default(),
        on_copy: None,
        target: None,
        given: Vec::new(),
        small_model: false,
        just_did: Vec::new(),
        input: None,
        copied: None,
        state: json!({ "text": "hi" }),
        ui_tree: json!({}),
        services: Vec::new(),
        skills: vec![],
        messages: vec!["type".into()],
        fields: Default::default(),
        earlier: Vec::new(),
        history,
    }
}

fn inspect(window_id: &str) -> ToolCall {
    ToolCall::InspectUi { window_id: Some(window_id.into()), code_lines: None }
}
