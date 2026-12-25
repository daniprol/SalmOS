//! The page of the settings about the agent: who it is, and the key for it.

use os_core::{
    AgentSettings, AgentSetup, ButtonKind, Command, Connection, Message, Provider, SystemInfo,
    TextStyle, UiNode,
};
use serde::Serialize;
use serde_json::json;

use crate::apps::widgets::{button, dim, input, row, send, text};

const NOBODY: &str = "Nobody";

/// What the person wrote about a server of their own, before they press Connect.
#[derive(Clone, Default, Serialize)]
pub struct Draft {
    address: Option<String>,
    large_model: Option<String>,
    small_model: Option<String>,
}

/// Handles a message from this page. All of it goes into the settings of the OS.
pub fn update(draft: &mut Draft, system: &SystemInfo, msg: &Message) -> Vec<Command> {
    let Some(setup) = &system.agent_setup else { return Vec::new() };
    let now = &system.settings.agent;
    let provider = setup.providers.iter().find(|provider| provider.id == now.provider);
    let picked = msg.index("index").unwrap_or(0);
    let value = msg.text("value").map(String::from);
    let models = || provider.and_then(|provider| provider.models.get(picked).cloned());
    let mut new = now.clone();
    match msg.msg_type.as_str() {
        // Every provider has other models.
        "provider" => {
            *draft = Draft::default();
            let chosen = picked.checked_sub(1).and_then(|index| setup.providers.get(index));
            let provider = chosen.map(|it| it.id.clone()).unwrap_or_default();
            new = AgentSettings { provider, ..AgentSettings::default() };
        }
        "large_model" if value.is_none() => new.large_model = models().unwrap_or_default(),
        "small_model" if value.is_none() => new.small_model = models().unwrap_or_default(),
        "address" => draft.address = value,
        "large_model" => draft.large_model = value,
        "small_model" => draft.small_model = value,
        "forget_key" => {
            return vec![send("os.secret", json!({ "name": now.provider, "value": "" }))];
        }
        _ => {}
    }
    if msg.msg_type == "connect" || msg.payload["submit"] == true {
        let written =
            |draft: &Option<String>, now: &str| draft.as_deref().unwrap_or(now).trim().to_string();
        let usual = provider.map(|provider| provider.address.as_str()).unwrap_or_default();
        let address = if now.address.is_empty() { usual } else { &now.address };
        new.address = written(&draft.address, address);
        new.large_model = written(&draft.large_model, &now.large_model);
        new.small_model = written(&draft.small_model, &now.small_model);
        *draft = Draft::default();
    }
    // Pressing Connect again tries again.
    if new == *now && msg.msg_type != "connect" {
        return Vec::new();
    }
    vec![send("os.setting", json!({ "key": "agent", "value": new }))]
}

pub fn view(draft: &Draft, system: &SystemInfo) -> Vec<UiNode> {
    let mut children = vec![status(system)];
    match &system.agent_setup {
        Some(setup) => children.extend(choice(draft, system, setup)),
        None => children.push(dim(
            "It was chosen with --brain when SalmOS started. Start SalmOS without that to choose \
             another one here.",
        )),
    }
    children.push(UiNode::Separator);
    children.push(UiNode::Checkbox {
        id: "os.setting:suggestions".into(),
        label: "Look at what I do and offer suggestions".into(),
        checked: system.settings.suggestions,
        done_style: false,
    });
    children
}

/// Whether there is an agent.
fn status(system: &SystemInfo) -> UiNode {
    let provider = &system.settings.agent.provider;
    let (title, words) = match &system.agent {
        Some(name) => {
            ("The agent is ready", format!("It is {name}. Press Ctrl+K and tell it what to do."))
        }
        None if system.agent_setup.is_some() && !provider.is_empty() => {
            ("Something is missing", "Fill in the fields below to connect the agent.".into())
        }
        None => (
            "No agent is connected",
            "The agent is a language model. It can change your apps, make new ones, and work with \
             your files. All the rest works without it."
                .into(),
        ),
    };
    let connection = system.agent_setup.as_ref().map(|setup| &setup.connection);
    let (title, news) = match connection {
        Some(Connection::Trying) => ("Connecting…", None),
        Some(Connection::Failed(why)) => {
            ("The agent can't be reached", Some(text(why, TextStyle::Error)))
        }
        _ => (title, None),
    };
    let words = text(words, TextStyle::Normal);
    UiNode::Group { label: title.into(), children: vec![news.unwrap_or(words)] }
}

fn choice(draft: &Draft, system: &SystemInfo, setup: &AgentSetup) -> Vec<UiNode> {
    let now = &system.settings.agent;
    let chosen = setup.providers.iter().position(|provider| provider.id == now.provider);
    let names = setup.providers.iter().map(|provider| provider.name.clone());
    let mut children = vec![labelled(
        "Who is the agent?",
        UiNode::Select {
            id: "provider".into(),
            options: [NOBODY.to_string()].into_iter().chain(names).collect(),
            selected_index: chosen.map_or(0, |index| index + 1),
        },
    )];
    let Some(provider) = chosen.map(|index| &setup.providers[index]) else {
        children.push(dim(
            "What you ask, and the windows that it is about, go to the one that you choose here.",
        ));
        return children;
    };
    if provider.models.is_empty() {
        children.extend(own_server(draft, now, provider));
        children.extend(key(system, setup, provider));
    } else {
        children.extend(key(system, setup, provider));
        let model = |id: &str, chosen: &str, usual: &str| {
            let chosen = if chosen.is_empty() { usual } else { chosen };
            UiNode::Select {
                id: id.into(),
                options: provider.models.clone(),
                selected_index: provider.models.iter().position(|it| it == chosen).unwrap_or(0),
            }
        };
        let large = model("large_model", &now.large_model, &provider.large_model);
        let small = model("small_model", &now.small_model, &provider.small_model);
        children.push(labelled("Model for your requests", large));
        children.push(labelled("Model for suggestions", small));
    }
    children
}

/// The key is only ever in an input that shows stars and belongs to the OS.
fn key(system: &SystemInfo, setup: &AgentSetup, provider: &Provider) -> Vec<UiNode> {
    let is_kept = system.secrets.contains(&provider.id);
    let is_needed = !provider.key_page.is_empty();
    if is_kept {
        let words = format!("The key is kept in {}.", setup.keys_go_to);
        let forget = button("forget_key", "Remove the key", true);
        return vec![labelled("Key", row(vec![forget])), dim(words)];
    }
    let mut field = input(
        &format!("os.secret:{}", provider.id),
        "",
        if is_needed { "Paste it here and press Enter" } else { "Only if the server wants one" },
    );
    if let UiNode::Input { secret, .. } = &mut field {
        *secret = true;
    }
    let mut words = Vec::new();
    if !provider.key_variable.is_empty() {
        words.push(format!("The key in the variable {} is used now.", provider.key_variable));
    } else if is_needed {
        words.push(format!("Get a key at {}.", provider.key_page));
    }
    words.push(format!("It will be kept in {}. The agent never sees it.", setup.keys_go_to));
    vec![labelled("Key", field), dim(words.join(" "))]
}

fn own_server(draft: &Draft, now: &AgentSettings, provider: &Provider) -> Vec<UiNode> {
    let field = |id, draft: &Option<String>, now: &str, example: &str| {
        input(id, draft.as_deref().unwrap_or(now), example)
    };
    let address = if now.address.is_empty() { &provider.address } else { &now.address };
    vec![
        labelled("Address", field("address", &draft.address, address, "http://…/v1")),
        labelled(
            "Model for your requests",
            field("large_model", &draft.large_model, &now.large_model, "Such as qwen3"),
        ),
        labelled(
            "Model for suggestions",
            field("small_model", &draft.small_model, &now.small_model, "The same one"),
        ),
        row(vec![UiNode::button("connect", "Connect", ButtonKind::Primary)]),
        dim("Ollama, LM Studio and every other server with the chat format of OpenAI work."),
    ]
}

fn labelled(label: &str, widget: UiNode) -> UiNode {
    UiNode::Column { gap: None, children: vec![text(label, TextStyle::Strong), widget] }
}
