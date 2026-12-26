//! The page of the settings about the agent: who it is, the key for it, and how much it may use.

use std::collections::BTreeMap;

use os_core::{
    AgentSettings, AgentSetup, Budget, ButtonKind, Command, Connection, Message, Provider,
    SystemInfo, TextStyle, UiNode, tr, tr_with, translation,
};
use serde_json::{Value, json};

use crate::apps::widgets::{button, dim, input, press_to_ask, row, section, send, spaced, text};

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
            return vec![set("agent", json!(AgentSettings { provider, ..Default::default() }))];
        }
        "try_again" => return vec![set("agent", json!(now))],
        "forget_key" => {
            return vec![send("os.secret", json!({ "name": now.provider, "value": "" }))];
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

fn set(key: &str, value: Value) -> Command {
    send("os.setting", json!({ "key": key, "value": value }))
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
        address: match written("address", &agent.address, "") {
            address if address.is_empty() => usual.address.clone(),
            address => address,
        },
        large_model: written("large_model", &agent.large_model, &usual.large_model),
        small_model: written("small_model", &agent.small_model, &usual.small_model),
    };
    drafts.clear();
    let mut commands = Vec::new();
    if new_agent != *agent {
        commands.push(set("agent", json!(new_agent)));
    }
    if new_budget != *budget {
        commands.push(set("budget", json!(new_budget)));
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

pub fn view(drafts: &Drafts, system: &SystemInfo) -> Vec<UiNode> {
    let mut parts = Vec::new();
    match &system.agent_setup {
        Some(setup) => parts.extend(choice(drafts, system, setup)),
        None => parts.push(section(
            tr("Who answers"),
            vec![
                text(system.agent.as_deref().unwrap_or(tr("Nobody")), TextStyle::Normal),
                dim(tr("This was chosen with --brain. Start SalmOS without it to choose here.")),
            ],
        )),
    }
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
    let is_own = !provider.address.is_empty();
    if is_own {
        let address = if now.address.is_empty() { &provider.address } else { &now.address };
        first.push(field(tr("Address"), "address", drafts, address, "http://…/v1"));
        first.push(dim(tr("Ollama, LM Studio, or any server with the chat format of OpenAI.")));
    }
    parts.push(section(tr("Who answers"), first));

    let models = section(tr("Models"), models(drafts, now, provider));
    let key = section(tr("Key"), key(system, setup, provider));
    parts.extend(if is_own { [models, key] } else { [key, models] });
    parts
}

fn models(drafts: &Drafts, now: &AgentSettings, provider: &Provider) -> Vec<UiNode> {
    let name = |now: &str, usual: &str| if now.is_empty() { usual.into() } else { now.to_string() };
    let large = name(&now.large_model, &provider.large_model);
    let small = name(&now.small_model, &provider.small_model);
    let children = vec![
        field(tr("For your requests"), "large_model", drafts, &large, tr("Such as qwen3")),
        field(tr("For suggestions"), "small_model", drafts, &small, tr("The same one")),
    ];
    let mut parts = vec![UiNode::Grid { cols: 2, gap: Some(16), children }];
    if !provider.models.is_empty() {
        parts.push(dim(tr_with(
            "You can write {models}.",
            &[("models", &provider.models.join(", "))],
        )));
    }
    parts
}

/// The key is only ever in an input that shows stars and belongs to the OS.
fn key(system: &SystemInfo, setup: &AgentSetup, provider: &Provider) -> Vec<UiNode> {
    let is_saved = system.secrets.contains(&provider.id);
    let is_needed = !provider.key_page.is_empty();
    let example = match (is_saved, is_needed) {
        (true, _) => tr("Paste another key to replace it"),
        (_, true) => tr("Paste the key here and press Enter"),
        _ => tr("If the server wants one"),
    };
    let mut field = input(&format!("os.secret:{}", provider.id), "", example);
    if let UiNode::Input { secret, .. } = &mut field {
        *secret = true;
    }
    if is_saved {
        let words =
            text(tr_with("Saved in {place}", &[("place", &setup.keys_go_to)]), TextStyle::Normal);
        return vec![row(vec![words, button("forget_key", tr("Remove"), true)]), field];
    }
    let mut words = Vec::new();
    if !provider.key_variable.is_empty() {
        words
            .push(tr_with("The key in {place} is used now.", &[("place", &provider.key_variable)]));
    } else if is_needed {
        words.push(tr_with("Get one at {page}.", &[("page", &provider.key_page)]));
    }
    let place = &setup.keys_go_to;
    words.push(tr_with(
        "It is kept in {place}. No app and no agent can read it.",
        &[("place", &place)],
    ));
    vec![field, dim(words.join(" "))]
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
            UiNode::Grid { cols: 3, gap: Some(16), children },
            UiNode::Checkbox {
                id: "os.setting:budget.save".into(),
                label: tr("Use the small model for background work after 80 % of a limit").into(),
                checked: budget.save,
                done_style: false,
            },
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
