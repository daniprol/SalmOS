//! The page of the settings about outside services: signing in, and which tools are on.

use os_core::{
    ButtonKind, Command, Connection, Message, OAuth, Service, ServiceInfo, ServiceTool, SignIn,
    SystemInfo, TextStyle, UiNode, tr, tr_with, translation,
};
use serde_json::json;

use crate::apps::app_words::for_people;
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
        return vec![dim(tr(
            "Start SalmOS without --brain to connect services such as GitHub here.",
        ))];
    };
    let service = &info.service;
    let names = system.services.iter().map(|info| info.service.name.clone());
    let state = match info.connection {
        Connection::Failed(_) => tr("Connection"),
        _ if info.is_connected => tr("Connected"),
        _ => tr("Connect"),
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
                dim(tr_with(
                    "{about}, for the agent and for apps that say that they need it.",
                    &[("about", &translation(&service.about).unwrap_or(&service.about))],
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
    let changes = tools(false);
    parts.push(section(tr("What it may read"), vec![
        reads,
        dim(
            tr("What the agent reads goes to the company of your model. Others can write things there to \
             trick it, so after reading it asks before it changes a file or sends something."),
        ),
    ]));
    if !changes.is_empty() {
        parts.push(section(
            tr("What it may change"),
            vec![
                spaced(6, changes),
                dim(tr(
                    "SalmOS asks you each time and shows you all of it. Undo can't take it back.",
                )),
            ],
        ));
    }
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

fn connection(info: &ServiceInfo, system: &SystemInfo) -> Vec<UiNode> {
    let service = &info.service;
    let place = system.agent_setup.as_ref().map_or("", |setup| &setup.keys_go_to);
    let mut parts = Vec::new();
    match &info.connection {
        Connection::Failed(why) => parts.push(text(why, TextStyle::Error)),
        Connection::Trying => parts.push(dim(match service.sign_in {
            SignIn::Key { .. } => tr("Trying your key…"),
            SignIn::Browser(_) => tr("Waiting for you in your web browser…"),
        })),
        Connection::Works => parts.push(text(tr("It works."), TextStyle::Normal)),
        Connection::Untried => {}
    }
    match &service.sign_in {
        SignIn::Key { page, .. } if info.is_connected => {
            let key = service.key_name();
            parts.push(row(vec![
                text(
                    tr_with("Your key is saved in {place}", &[("place", &place)]),
                    TextStyle::Normal,
                ),
                button(&sign_in(service), tr("Try it"), true),
                disconnect(&key, tr("Remove")),
            ]));
            parts.push(secret(&key, tr("Paste another key to replace it")));
            parts.push(dim(tr_with("Make another one at {page}.", &[("page", &page)])));
        }
        SignIn::Key { page, advice, .. } => {
            parts.push(secret(&service.key_name(), tr("Paste the key here and press Enter")));
            parts.push(dim(format!(
                "{} {}",
                tr_with("Make a key at {page}.", &[("page", &page)]),
                translation(advice).unwrap_or(advice)
            )));
            parts.push(dim(tr_with(
                "It is kept in {place}. No app and no agent can read it.",
                &[("place", &place)],
            )));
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
            text(tr("First, make a client of your own. You need it only once."), TextStyle::Normal),
            secret(&oauth.client, tr("Paste its JSON file here and press Enter")),
            dim(tr_with(
                "Make it at {page}, of the kind Desktop app. It is kept in {place}. No app and no agent \
                 can read it.",
                &[("page", &oauth.client_page), ("place", &place)],
            )),
        ];
    }
    let label = if info.is_connected { tr("Sign in again") } else { tr("Sign in") };
    let kind = if info.is_connected { ButtonKind::Normal } else { ButtonKind::Primary };
    let mut buttons = vec![UiNode::button(&sign_in(service), label, kind)];
    if info.is_connected {
        buttons.push(disconnect(&service.key_name(), tr("Sign out")));
    }
    buttons.push(disconnect(&oauth.client, tr("Remove your client")));
    vec![
        row(buttons),
        dim(tr(
            "Your web browser opens. It asks you only for what is switched on below, so sign in again \
             after you switch on more.",
        )),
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
