//! The page of the settings about the agent: who it is, and how much it may use. Its key is in `agent_key`.

use std::collections::BTreeMap;

use os_core::{
    AgentSettings, AgentSetup, Budget, ButtonKind, Command, Connection, Message, Provider,
    SystemInfo, TextStyle, UiNode, tr, tr_with, translation,
};
use serde_json::json;

use super::agent_key::key;
use super::{other_agents, outside};
use crate::apps::DRAWER_ID;
use crate::apps::widgets::{
    button, change_setting, checkbox, dim, forget_secret, input, open_app, press_to_ask, row,
    section, spaced, text,
};

/// What the person wrote in a field, by its name, until it is saved.
pub type Drafts = BTreeMap<String, String>;

/// Handles a message from this page. All of it goes into the settings of the OS.
pub fn update(drafts: &mut Drafts, system: &SystemInfo, msg: &Message) -> Vec<Command> {
    let now = &system.settings.agent;
    match msg.msg_type.as_str() {
        // Every provider has other models.
        "provider" => {
            drafts.clear();
            let providers = system.agent_setup.iter().flat_map(|setup| &setup.providers);
            let index = msg.index("index").unwrap_or_default();
            let chosen = [None].into_iter().chain(providers.map(Some)).nth(index).flatten();
            let provider = chosen.map(|it| it.id.clone()).unwrap_or_default();
            return vec![change_setting(
                "agent",
                json!(AgentSettings { provider, ..Default::default() }),
            )];
        }
        "effort" => {
            let efforts = provider_of(system).map_or(&[][..], |provider| &provider.efforts);
            let place = msg.index("index").unwrap_or_default().checked_sub(1);
            let effort = place.and_then(|place| efforts.get(place)).cloned().unwrap_or_default();
            let mut agent = now.clone();
            match msg.text("arg") {
                Some("large") => agent.large_effort = effort,
                Some("small") => agent.small_effort = effort,
                _ => return Vec::new(),
            }
            return vec![change_setting("agent", json!(agent))];
        }
        "get_other" | "sign_in_other" => return other_agents::update(system, msg),
        "add_outside" => return outside::update(system, msg),
        "open_connections" => return vec![open_app(DRAWER_ID, "connection", json!({}), true)],
        "try_again" => return vec![change_setting("agent", json!(now))],
        "forget_key" => {
            let name = provider_of(system).map(|it| it.key_name(address(drafts, system, it)));
            return name.iter().map(|name| forget_secret(name)).collect();
        }
        "field" => {
            if let (Some(name), Some(value)) = (msg.text("arg"), msg.text("value")) {
                drafts.insert(name.into(), value.into());
            }
        }
        _ => {}
    }
    if msg.msg_type == "save" || msg.payload["submit"] == true {
        save(drafts, system)
    } else {
        vec![]
    }
}

fn save(drafts: &mut Drafts, system: &SystemInfo) -> Vec<Command> {
    let (agent, budget) = (&system.settings.agent, &system.settings.budget);
    let Ok(new_budget) = with_limits(budget, drafts) else { return Vec::new() };
    let usual = provider_of(system).cloned().unwrap_or_default();
    let written = |name: &str, now: &str, usual: &str| {
        let value = drafts.get(name).map_or(now, |draft| draft.trim());
        // Then a new version of SalmOS can choose a newer model.
        if value == usual { String::new() } else { value.to_string() }
    };
    let new_agent = AgentSettings {
        provider: agent.provider.clone(),
        address: match written("address", &agent.address, &usual.address) {
            address if address.is_empty() && is_own(&usual) => usual.address.clone(),
            address => address,
        },
        large_model: written("large_model", &agent.large_model, &usual.large_model),
        small_model: written("small_model", &agent.small_model, &usual.small_model),
        ..agent.clone()
    };
    drafts.clear();
    let mut commands = Vec::new();
    if new_agent != *agent {
        commands.push(change_setting("agent", json!(new_agent)));
    }
    if new_budget != *budget {
        commands.push(change_setting("budget", json!(new_budget)));
    }
    commands
}

/// The budget with what the person wrote. An empty field means no limit.
fn with_limits(now: &Budget, drafts: &Drafts) -> Result<Budget, String> {
    let number = |name: &str, now: f64| {
        let Some(draft) = drafts.get(name).map(|draft| draft.trim()) else { return Ok(now) };
        let written = if draft.is_empty() { "0" } else { draft };
        let number = written.parse().ok().filter(|it: &f64| it.is_finite() && *it >= 0.0);
        number.ok_or_else(|| {
            tr_with("`{draft}` is not a number. Write it like 5 or 2.50", &[("draft", &draft)])
        })
    };
    Ok(Budget {
        daily_usd: number("daily_usd", now.daily_usd)?,
        monthly_usd: number("monthly_usd", now.monthly_usd)?,
        request_tokens: number("request_tokens", now.request_tokens as f64)? as u64,
        ..now.clone()
    })
}

fn provider_of(system: &SystemInfo) -> Option<&Provider> {
    let providers = &system.agent_setup.as_ref()?.providers;
    providers.iter().find(|provider| provider.id == system.settings.agent.provider)
}

/// A server of the person's own has no page where one gets a key.
pub(super) fn is_own(provider: &Provider) -> bool {
    provider.key_page.is_empty()
}

/// The address as the page shows it, also when it is not saved yet.
pub(super) fn address<'a>(
    drafts: &'a Drafts,
    system: &'a SystemInfo,
    provider: &'a Provider,
) -> &'a str {
    let saved = &system.settings.agent.address;
    let usual = if saved.is_empty() { &provider.address } else { saved };
    drafts.get("address").unwrap_or(usual)
}

pub fn view(drafts: &Drafts, system: &SystemInfo) -> Vec<UiNode> {
    let mut parts = Vec::new();
    if let Some(why) = &system.suggestion_problem {
        let words = tr_with("The last suggestion for new mail failed: {why}", &[("why", why)]);
        parts.push(text(words, TextStyle::Error));
    }
    match &system.agent_setup {
        Some(setup) => parts.extend(choice(drafts, system, setup)),
        None => parts.push(section(
            tr("Who answers"),
            vec![
                text(system.agent.as_deref().unwrap_or(tr("Nobody")), TextStyle::Normal),
                dim(tr(
                    "This was chosen with --brain or --env-file. Start SalmOS without them to choose here.",
                )),
            ],
        )),
    }
    if !system.services.is_empty() {
        parts.push(row(vec![
            text(tr("Skills and connections are in the App drawer"), TextStyle::Normal),
            button("open_connections", tr("Open"), true),
        ]));
    }
    parts.extend(other_agents::view(system));
    parts.extend(outside::view(system));
    parts.push(limits(drafts, &system.settings.budget));
    if !drafts.is_empty() {
        let problem = with_limits(&system.settings.budget, drafts).err();
        let mut save = UiNode::button("save", tr("Save"), ButtonKind::Primary);
        if let UiNode::Button { disabled, .. } = &mut save {
            *disabled = problem.is_some();
        }
        let words = problem.map(|problem| text(problem, TextStyle::Error));
        parts.push(row(vec![save, words.unwrap_or_else(|| dim(tr("Not saved yet")))]));
    }
    vec![spaced(22, parts)]
}

fn choice(drafts: &Drafts, system: &SystemInfo, setup: &AgentSetup) -> Vec<UiNode> {
    let mut parts = Vec::new();
    if let Connection::Failed(why) = &setup.connection {
        parts.push(row(vec![
            text(tr_with("The agent can't be reached: {why}", &[("why", &why)]), TextStyle::Error),
            button("try_again", tr("Try again"), true),
        ]));
    }
    let chosen = provider_of(system);
    let place = setup.providers.iter().position(|provider| Some(provider) == chosen);
    let names = setup
        .providers
        .iter()
        .map(|provider| translation(&provider.name).unwrap_or(&provider.name).to_string());
    let who = UiNode::Select {
        id: "provider".into(),
        options: [tr("Nobody").to_string()].into_iter().chain(names).collect(),
        selected_index: place.map_or(0, |place| place + 1),
    };
    let words = match (&setup.connection, &system.agent) {
        (_, None) if chosen.is_none() => tr("The agent can change your apps and make new ones"),
        (_, None) => tr("Not connected yet"),
        (Connection::Trying, _) => tr("Connecting…"),
        (Connection::Failed(_), _) => tr("Not connected"),
        _ => &tr_with("Ready. {keys} and say what to do.", &[("keys", &press_to_ask(system))]),
    };
    let mut first = vec![row(vec![who, dim(words)])];
    let Some(provider) = chosen else {
        first.push(dim(tr(
            "What you ask, and the windows that it is about, go to the one that you choose.",
        )));
        parts.push(section(tr("Who answers"), first));
        return parts;
    };
    let now = &system.settings.agent;
    let is_own = is_own(provider);
    if !provider.address.is_empty() {
        let address = address(drafts, system, provider);
        first.push(field(tr("Address"), "address", drafts, address, "http://…/v1"));
        first.push(dim(if is_own {
            tr("Ollama, LM Studio, or any server with the chat format of OpenAI.").to_string()
        } else {
            let address = "https://<resource>.openai.azure.com/openai/v1";
            tr_with(
                "For Azure, write {address} and the names of your deployments as the models.",
                &[("address", &address)],
            )
        }));
    }
    parts.push(section(tr("Who answers"), first));

    let models = section(tr("Models"), models(drafts, now, provider));
    let key = section(tr("Key"), key(drafts, system, setup, provider));
    parts.extend(if is_own { [models, key] } else { [key, models] });
    parts
}

fn models(drafts: &Drafts, now: &AgentSettings, provider: &Provider) -> Vec<UiNode> {
    let name = |now: &str, usual: &str| if now.is_empty() { usual.into() } else { now.to_string() };
    let large = name(&now.large_model, &provider.large_model);
    let small = name(&now.small_model, &provider.small_model);
    let children = vec![
        field(tr("For your requests"), "large_model", drafts, &large, tr("Such as qwen3")),
        effort("effort:large", &now.large_effort, provider),
        field(tr("For small tasks"), "small_model", drafts, &small, tr("The same one")),
        effort("effort:small", &now.small_effort, provider),
    ];
    let mut parts = vec![UiNode::Grid { cols: 2, gap: Some(16), children, least: None }];
    if !provider.models.is_empty() {
        parts.push(dim(tr_with(
            "You can write {models}.",
            &[("models", &provider.models.join(", "))],
        )));
    }
    parts
}

/// How much a model thinks. The names are those of the providers, like the names of the models.
fn effort(id: &str, now: &str, provider: &Provider) -> UiNode {
    let place = provider.efforts.iter().position(|effort| effort == now);
    let select = UiNode::Select {
        id: id.into(),
        options: [tr("Usual").to_string()].into_iter().chain(provider.efforts.clone()).collect(),
        selected_index: place.map_or(0, |place| place + 1),
    };
    spaced(6, vec![dim(tr("How much it thinks")), select])
}

fn limits(drafts: &Drafts, budget: &Budget) -> UiNode {
    let dollars = |limit: f64| if limit > 0.0 { format!("{limit:.2}") } else { String::new() };
    let tokens = match budget.request_tokens {
        0 => String::new(),
        tokens => tokens.to_string(),
    };
    let limit = |label, name, now: &str| field(label, name, drafts, now, tr("No limit"));
    let children = vec![
        limit(tr("Dollars a day"), "daily_usd", &dollars(budget.daily_usd)),
        limit(tr("Dollars a month"), "monthly_usd", &dollars(budget.monthly_usd)),
        limit(tr("Tokens a request"), "request_tokens", &tokens),
    ];
    section(
        tr("Limits"),
        vec![
            UiNode::Grid { cols: 3, gap: Some(16), children, least: None },
            checkbox(
                "os.setting:budget.save",
                tr("Use the small model for background work after 80 % of a limit"),
                budget.save,
            ),
            dim(tr(
                "The money is an estimate from public prices. Your provider's bill can differ.",
            )),
        ],
    )
}

fn field(label: &str, name: &str, drafts: &Drafts, now: &str, example: &str) -> UiNode {
    let value = drafts.get(name).map_or(now, String::as_str);
    spaced(6, vec![dim(label), input(&format!("field:{name}"), value, example)])
}
