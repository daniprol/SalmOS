//! The page in Settings where the person chooses the agent.

use std::sync::{Arc, Mutex};

use os_core::{
    AgentRequest, AgentSettings, BouncerDecision, EventRecord, OsError, Provider, Secrets, ToolCall,
};

use super::*;
use crate::runtime::Agents;

const PATIENCE: std::time::Duration = std::time::Duration::from_secs(30);

/// Says its name, and can only be reached when the name has no `wrong` in it.
struct Named(String);

impl Brain for Named {
    fn classify_event(&mut self, _: &EventRecord, _: &Value) -> BouncerDecision {
        BouncerDecision::Ignore
    }
    fn reason(&mut self, _: &AgentRequest) -> Result<Vec<ToolCall>, OsError> {
        Ok(vec![ToolCall::Reply { text: format!("I am {}", self.0) }])
    }
    fn check(&mut self) -> Result<(), OsError> {
        if self.0.contains("wrong") { Err(OsError::Brain("no such model".into())) } else { Ok(()) }
    }
    fn name(&self) -> String {
        self.0.clone()
    }
}

/// A desk where the person can choose between `Cloud`, which needs a key, and an own server.
fn desk_with_choice() -> Desk {
    let mut desk = desk(&[]);
    let cloud = Provider {
        id: "cloud".into(),
        name: "Cloud".into(),
        models: vec!["big".into(), "tiny".into()],
        large_model: "big".into(),
        small_model: "tiny".into(),
        key_page: "cloud.example/keys".into(),
        ..Provider::default()
    };
    let own = Provider {
        id: "own".into(),
        name: "Mine".into(),
        address: "http://localhost:1/v1".into(),
        ..Provider::default()
    };
    let keys = Arc::new(Mutex::new(false));
    let has_key = keys.clone();
    desk.os.secrets = Some(Secrets {
        names: Vec::new(),
        place: "a safe".into(),
        keep: Arc::new(move |name, key| {
            assert_eq!(name, "cloud");
            *keys.lock().unwrap() = !key.is_empty();
            Ok(())
        }),
    });
    let connect = move |settings: &AgentSettings| {
        let model = match settings.provider.as_str() {
            "cloud" if *has_key.lock().unwrap() => match settings.large_model.as_str() {
                "" => "big",
                other => other,
            },
            "own" => &settings.large_model,
            _ => "",
        };
        (!model.is_empty()).then(|| Box::new(Named(model.into())) as Box<dyn Brain>)
    };
    desk.os.agents = Some(Agents { providers: vec![cloud, own], connect: Box::new(connect) });
    open_agent_page(&mut desk);
    desk
}

/// Opens the page like the button in the agent box does.
fn open_agent_page(desk: &mut Desk) {
    let message = json!({ "msg_type": "tab", "payload": { "index": 1 } });
    desk.os("os.open", json!({ "app": "settings", "reuse": true, "message": message }));
}

/// The page after everything that the person started is done.
#[track_caller]
fn page(desk: &mut Desk) -> String {
    assert!(desk.os.run_until_idle(PATIENCE));
    desk.text("settings")
}

#[track_caller]
fn shows(desk: &mut Desk, text: &str) {
    let page = page(desk);
    assert!(page.contains(text), "`{text}` is not in {page}");
}

#[test]
fn a_provider_and_its_key_connect_the_agent_without_a_restart() {
    let mut desk = desk_with_choice();
    shows(&mut desk, "No agent is connected");
    desk.act("settings", "provider", Interaction::Pick(1));
    shows(&mut desk, "Something is missing");
    shows(&mut desk, "Get a key at cloud.example/keys. It will be kept in a safe.");

    desk.act("settings", "os.secret:cloud", Interaction::Submit("sk-123".into()));
    shows(&mut desk, "It is big.");
    shows(&mut desk, "The key is kept in a safe.");
    desk.act("settings", "large_model", Interaction::Pick(1));
    shows(&mut desk, "It is tiny.");
    desk.os("os.ask", json!({ "prompt": "who are you?" }));
    assert!(desk.os.run_until_idle(PATIENCE));
    assert_eq!(desk.os.agent_status().exchanges[0].reply, "I am tiny");

    desk.click("settings", "forget_key");
    shows(&mut desk, "Something is missing");
    desk.act("settings", "provider", Interaction::Pick(0));
    shows(&mut desk, "No agent is connected");
    assert_eq!(desk.os.system_info().settings.agent, AgentSettings::default());
}

#[test]
fn a_server_of_ones_own_needs_an_address_and_a_model() {
    let mut desk = desk_with_choice();
    desk.act("settings", "provider", Interaction::Pick(2));
    desk.write("settings", "large_model", "wrong");
    shows(&mut desk, "Something is missing");
    desk.click("settings", "connect");
    shows(&mut desk, "The agent can't be reached");
    shows(&mut desk, "no such model");
    let written = desk.os.system_info().settings.agent;
    assert_eq!(
        (written.address.as_str(), written.large_model.as_str()),
        ("http://localhost:1/v1", "wrong")
    );

    desk.act("settings", "large_model", Interaction::Submit(" qwen ".into()));
    shows(&mut desk, "It is qwen.");
}

#[test]
fn news_about_an_old_agent_do_not_count() {
    let mut desk = desk_with_choice();
    desk.act("settings", "provider", Interaction::Pick(2));
    for model in ["wrong", "right"] {
        desk.act("settings", "large_model", Interaction::Submit(model.into()));
    }
    shows(&mut desk, "It is right.");
}

#[test]
fn a_task_ends_when_its_agent_is_gone() {
    let mut desk = desk_with_choice();
    desk.act("settings", "provider", Interaction::Pick(2));
    desk.act("settings", "large_model", Interaction::Submit("qwen".into()));
    assert!(desk.os.run_until_idle(PATIENCE));
    desk.os("os.ask", json!({ "prompt": "first" }));
    desk.os("os.ask", json!({ "prompt": "second" }));
    desk.act("settings", "provider", Interaction::Pick(0));
    assert!(desk.os.run_until_idle(PATIENCE));
    let outcomes = format!("{:?}", desk.os.agent_status().exchanges);
    assert!(outcomes.contains("I am qwen"), "the question was already asked: {outcomes}");
    assert!(outcomes.contains("the agent was disconnected"), "{outcomes}");
}

#[test]
fn an_agent_from_the_command_line_can_only_be_looked_at() {
    let mut desk = desk_with(&[], Some(Box::new(Named("claude-opus-5-6".into()))));
    open_agent_page(&mut desk);
    shows(&mut desk, "It is claude-opus-5-6.");
    shows(&mut desk, "chosen with --brain");
    assert!(desk.window("settings").find("provider").is_none());
}
