//! The page of the settings about outside services: signing in, and which tools are on.

use os_core::{
    ButtonKind, Command, Connection, Message, OAuth, Service, ServiceInfo, ServiceTool, SignIn,
    SystemInfo, TextStyle, UiNode,
};
use serde_json::json;

use crate::apps::widgets::{button, dim, input, row, section, send, spaced, text};

/// Handles a message from this page. `open` is the service that it shows.
pub fn update(open: &mut usize, system: &SystemInfo, msg: &Message) -> Vec<Command> {
    match msg.msg_type.as_str() {
        "service" => *open = msg.index("index").unwrap_or(0),
        "disconnect" => {
            if let Some(name) = msg.text("arg") {
                return vec![send("os.secret", json!({ "name": name, "value": "" }))];
            }
        }
        "tool" => {
            let tools = system.services.iter().flat_map(|info| &info.service.tools);
            let known = tools.into_iter().find(|tool| Some(&*tool.id) == msg.text("arg"));
            if let (Some(tool), Some(on)) = (known, msg.payload["checked"].as_bool()) {
                let mut chosen = system.settings.tools.clone();
                chosen.insert(tool.id.clone(), on);
                return vec![send("os.setting", json!({ "key": "tools", "value": chosen }))];
            }
        }
        _ => {}
    }
    Vec::new()
}

pub fn view(open: usize, system: &SystemInfo) -> Vec<UiNode> {
    let Some(info) = system.services.get(open).or_else(|| system.services.first()) else {
        return vec![dim("Start SalmOS without --brain to connect services such as GitHub here.")];
    };
    let service = &info.service;
    let names = system.services.iter().map(|info| info.service.name.clone());
    let state = match info.connection {
        Connection::Failed(_) => "Connection",
        _ if info.is_connected => "Connected",
        _ => "Connect",
    };
    let mut parts = vec![
        spaced(
            6,
            vec![
                UiNode::Radio {
                    id: "service".into(),
                    options: names.collect(),
                    selected_index: system.services.iter().position(|it| it == info).unwrap_or(0),
                },
                dim(format!(
                    "{}, for the agent and for apps that say that they need it.",
                    service.about
                )),
            ],
        ),
        section(state, connection(info, system)),
    ];
    let tools = |only_reads: bool| {
        let tools = service.tools.iter().filter(move |tool| tool.only_reads == only_reads);
        tools.map(|tool| switch(tool, system)).collect::<Vec<_>>()
    };
    let reads = spaced(6, tools(true));
    let changes = spaced(6, tools(false));
    parts.push(section("What it may read", vec![
        reads,
        dim(
            "What the agent reads goes to the company of your model. Others can write things there to \
             trick it, so after reading it asks before it changes a file or sends something.",
        ),
    ]));
    parts.push(section(
        "What it may change",
        vec![
            changes,
            dim("SalmOS asks you each time and shows you all of it. Undo can't take it back."),
        ],
    ));
    vec![spaced(22, parts)]
}

fn switch(tool: &ServiceTool, system: &SystemInfo) -> UiNode {
    UiNode::Checkbox {
        id: format!("tool:{}", tool.id),
        label: for_people(&tool.about).into(),
        checked: system.settings.tools.get(&tool.id).copied().unwrap_or(tool.only_reads),
        done_style: false,
    }
}

/// Without the examples and hints for models.
fn for_people(about: &str) -> &str {
    let end = [", such as", ". "].iter().filter_map(|it| about.find(it)).min();
    &about[..end.unwrap_or(about.len())]
}

fn connection(info: &ServiceInfo, system: &SystemInfo) -> Vec<UiNode> {
    let service = &info.service;
    let place = system.agent_setup.as_ref().map_or("", |setup| &setup.keys_go_to);
    let mut parts = Vec::new();
    match &info.connection {
        Connection::Failed(why) => parts.push(text(why, TextStyle::Error)),
        Connection::Trying => parts.push(dim(match service.sign_in {
            SignIn::Key { .. } => "Trying your key…",
            SignIn::Browser(_) => "Waiting for you in your web browser…",
        })),
        Connection::Works => parts.push(text("It works.", TextStyle::Normal)),
        Connection::Untried => {}
    }
    match &service.sign_in {
        SignIn::Key { page, .. } if info.is_connected => {
            let key = service.key_name();
            parts.push(row(vec![
                text(format!("Your key is saved in {place}"), TextStyle::Normal),
                button(&sign_in(service), "Try it", true),
                disconnect(&key, "Remove"),
            ]));
            parts.push(secret(&key, "Paste another key to replace it"));
            parts.push(dim(format!("Make another one at {page}.")));
        }
        SignIn::Key { page, advice, .. } => {
            parts.push(secret(&service.key_name(), "Paste the key here and press Enter"));
            parts.push(dim(format!("Make a key at {page}. {advice}")));
            parts.push(dim(format!("It is kept in {place}. No app and no agent can read it.")));
        }
        SignIn::Browser(oauth) => parts.extend(with_browser(info, oauth, system, place)),
    }
    parts
}

/// Google lets nobody in without a client, and SalmOS has none that all people could share.
fn with_browser(
    info: &ServiceInfo,
    oauth: &OAuth,
    system: &SystemInfo,
    place: &str,
) -> Vec<UiNode> {
    let service = &info.service;
    let has_client = system.secrets.contains(&oauth.client);
    if !has_client {
        return vec![
            text("First, make a client of your own. You need it only once.", TextStyle::Normal),
            secret(&oauth.client, "Paste its JSON file here and press Enter"),
            dim(format!(
                "Make it at {}, of the kind Desktop app. It is kept in {place}. No app and no agent \
                 can read it.",
                oauth.client_page
            )),
        ];
    }
    let label = if info.is_connected { "Sign in again" } else { "Sign in" };
    let kind = if info.is_connected { ButtonKind::Normal } else { ButtonKind::Primary };
    let mut buttons = vec![UiNode::button(&sign_in(service), label, kind)];
    if info.is_connected {
        buttons.push(disconnect(&service.key_name(), "Sign out"));
    }
    buttons.push(disconnect(&oauth.client, "Remove your client"));
    vec![
        row(buttons),
        dim(
            "Your web browser opens. It asks you only for what is switched on below, so sign in again \
             after you switch on more.",
        ),
    ]
}

fn sign_in(service: &Service) -> String {
    format!("os.sign_in:{}", service.id)
}

fn disconnect(key: &str, label: &str) -> UiNode {
    button(&format!("disconnect:{key}"), label, true)
}

/// A key is only ever in an input that shows stars and belongs to the OS.
fn secret(name: &str, example: &str) -> UiNode {
    let mut field = input(&format!("os.secret:{name}"), "", example);
    if let UiNode::Input { secret, .. } = &mut field {
        *secret = true;
    }
    field
}
