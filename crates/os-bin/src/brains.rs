//! Connects the agent: the one that `--brain` chose, or the one from the settings.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::Receiver;

use os_adapters::brain_stdio::StdioBrain;
use os_adapters::chat;
use os_adapters::gateway::{Gateway, GatewayConfig, Provider, ReadKey};
use os_adapters::other_agents::{self, Teach};
use os_adapters::secrets::Keys;
use os_adapters::services;
use os_core::{
    AgentProgram, AgentRequest, AgentSettings, Brain, ChatConnect, OsError, Secrets, Services,
};
use os_engine::harness::{DemoBrain, RecordingBrain, ReplayBrain, prompt};
use os_engine::runtime::Agents;

use crate::env_file::EnvFile;
use crate::options::{BrainChoice, Options};

/// What the runtime needs to know about agents and services. Either `brain` or `agents` is empty: only in the
/// settings can the person choose another agent.
#[derive(Default)]
pub struct AgentParts {
    pub brain: Option<Box<dyn Brain>>,
    pub agents: Option<Agents>,
    /// Agents of others, which work with any `brain` and without one.
    pub programs: Vec<AgentProgram>,
    pub secrets: Option<Secrets>,
    pub services: Option<Services>,
    /// For the passwords of the mail, and for who the person is on the server.
    pub keys: Option<Arc<Keys>>,
    pub chat: Option<ChatConnect>,
}

/// `answers` are the lines from stdin that answer the stdio brain's questions.
pub fn connect(options: &Options, answers: Receiver<String>) -> Result<AgentParts, OsError> {
    let keys = keys(options);
    let file = options.env_file.as_deref().map(EnvFile::read).transpose()?.unwrap_or_default();
    let variable = move |name: &str| variable(name).or_else(|| file.get(name));
    let folder = keys_file(options).parent().map(PathBuf::from).unwrap_or_default();
    // They start in another folder.
    let folder = std::env::current_dir().map(|here| here.join(&folder)).unwrap_or(folder);
    let key = |provider| variable(key_variable(provider));
    let safe = AgentParts {
        chat: Some(chat::connect(keys.clone())),
        programs: other_agents::programs(&keys, &folder, key, &teach()),
        secrets: Some(secrets(&keys)),
        services: Some(services::connect(keys.clone(), options.workspace.clone())),
        keys: Some(keys.clone()),
        ..AgentParts::default()
    };
    let brain: Box<dyn Brain> = match options.brain() {
        BrainChoice::Settings => return Ok(from_settings(keys, safe, variable)),
        BrainChoice::None => return Ok(safe),
        BrainChoice::Demo => Box::new(DemoBrain::default()),
        BrainChoice::Stdio => Box::new(StdioBrain::new(Box::new(std::io::stdout()), answers)),
        BrainChoice::Http => Box::new(Gateway::new(from_environment(variable)?)),
        BrainChoice::Replay(path) => Box::new(ReplayBrain::from_file(&path)?),
    };
    let brain = match &options.record_brain {
        Some(path) => Box::new(RecordingBrain::new(brain, path)?),
        None => brain,
    };
    Ok(AgentParts { brain: Some(brain), ..safe })
}

/// An environment variable that is not empty.
fn variable(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|value| !value.is_empty())
}

/// The file with the keys, or with only their names when this computer has a keyring.
pub fn keys_file(options: &Options) -> PathBuf {
    let file = |folder: PathBuf| folder.join("salmos").join("keys.json");
    let config = || Some(PathBuf::from(variable("XDG_CONFIG_HOME")?));
    let windows = || Some(PathBuf::from(variable("APPDATA")?));
    let home = || Some(PathBuf::from(variable("HOME")?).join(".config"));
    let usual = || config().or_else(windows).or_else(home).map(file);
    options.keys.clone().or_else(usual).unwrap_or_else(|| "./.salmos/keys.json".into())
}

/// The keys that SalmOS keeps for the person.
pub fn keys(options: &Options) -> Arc<Keys> {
    Arc::new(match &options.keys {
        Some(path) => Keys::in_file(path.clone()),
        None => Keys::open(keys_file(options)),
    })
}

/// Where the person's keys and passwords go.
pub fn secrets(keys: &Arc<Keys>) -> Secrets {
    let names = keys.names().unwrap_or_else(|problem| {
        eprintln!("keys: {problem}");
        Vec::new()
    });
    let (safe, shown) = (keys.clone(), keys.clone());
    Secrets {
        names,
        place: Box::new(move || shown.place()),
        keep: Arc::new(move |name, key| safe.keep(name, key)),
    }
}

/// The person chooses the agent on the screen, and enters the key there.
fn from_settings(
    keys: Arc<Keys>,
    safe: AgentParts,
    variable: impl Fn(&str) -> Option<String> + Send + 'static,
) -> AgentParts {
    let agents = Agents {
        providers: Provider::ALL.map(|provider| describe(provider, &variable)).to_vec(),
        connect: Box::new(move |settings| {
            let config = chosen(settings, &keys, &variable)?;
            Some(Box::new(Gateway::new(config)))
        }),
    };
    AgentParts { agents: Some(agents), ..safe }
}

/// The variable that other programs use for a key of this provider too.
fn key_variable(provider: Provider) -> &'static str {
    match provider {
        Provider::Anthropic => "ANTHROPIC_API_KEY",
        Provider::OpenAi => "OPENAI_API_KEY",
        Provider::Gemini => "GEMINI_API_KEY",
        Provider::OwnServer => "SALMOS_BRAIN_KEY",
    }
}

/// The provider as the settings show it.
fn describe(provider: Provider, variable: impl Fn(&str) -> Option<String>) -> os_core::Provider {
    let (large_model, small_model) = provider.default_models().unwrap_or_default();
    let has_address = matches!(provider, Provider::OpenAi | Provider::OwnServer);
    let name = key_variable(provider);
    os_core::Provider {
        id: provider.id().into(),
        name: provider.name().into(),
        models: provider.models().iter().map(|model| model.to_string()).collect(),
        large_model: large_model.into(),
        small_model: small_model.into(),
        key_page: provider.key_page().into(),
        key_variable: variable(name).map(|_| name.into()).unwrap_or_default(),
        address: if has_address { provider.base_url().into() } else { String::new() },
        efforts: provider.efforts().iter().map(|effort| effort.to_string()).collect(),
    }
}

/// The gateway for the settings, or `None` while something is missing. A key that the person
/// entered wins over one from the environment.
fn chosen(
    settings: &AgentSettings,
    keys: &Arc<Keys>,
    variable: impl Fn(&str) -> Option<String>,
) -> Option<GatewayConfig> {
    let id = Provider::from_id(&settings.provider)?;
    let is_own = id == Provider::OwnServer;
    // Azure is a server of one's own for some people, and it has a format of its own all the same.
    let provider = if is_own { Provider::of_address(&settings.address) } else { id };
    let has_address = (is_own || id == Provider::OpenAi) && !settings.address.is_empty();
    let key_name = describe(id, &variable).key_name(&settings.address);
    // The key of OpenAI in the environment is not for somebody else's server.
    let is_for_it = is_own || key_name == id.id();
    let in_environment = variable(key_variable(id)).filter(|_| is_for_it);
    let has_key =
        in_environment.is_some() || keys.names().is_ok_and(|names| names.contains(&key_name));
    let keys = keys.clone();
    let key: ReadKey =
        Arc::new(move || Ok(keys.read(&key_name)?.or_else(|| in_environment.clone())));

    let mut config = GatewayConfig {
        key,
        architect_effort: settings.large_effort.clone(),
        bouncer_effort: settings.small_effort.clone(),
        ..new_config(provider)
    };
    if has_address {
        config.base_url = settings.address.clone();
    }
    if is_own || !settings.large_model.is_empty() {
        config.architect_model = settings.large_model.clone();
    }
    if is_own {
        config.bouncer_model = settings.large_model.clone();
    }
    if !settings.small_model.is_empty() {
        config.bouncer_model = settings.small_model.clone();
    }
    let is_ready = if is_own { has_address && !config.architect_model.is_empty() } else { has_key };
    is_ready.then_some(config)
}

/// Everything but the key.
fn new_config(provider: Provider) -> GatewayConfig {
    GatewayConfig {
        system_prompt: prompt::system_prompt(),
        quick_prompt: prompt::quick_prompt,
        tools: prompt::tool_schemas(),
        render: render_without_history,
        ..GatewayConfig::new(provider, Arc::new(|| Ok(None)))
    }
}

/// What programs of others learn about SalmOS.
fn teach() -> Teach {
    Teach {
        tools: prompt::tool_schemas(),
        guide: prompt::system_prompt(),
        render: prompt::for_program,
    }
}

/// `--brain http`: which server to ask, from the variables that `--help` describes.
fn from_environment(variable: impl Fn(&str) -> Option<String>) -> Result<GatewayConfig, OsError> {
    let problem = |text: String| OsError::Brain(text);
    let url = variable("SALMOS_BRAIN_URL");
    let provider = match (variable("SALMOS_PROVIDER"), &url) {
        (Some(id), _) => Provider::from_id(&id).ok_or_else(|| {
            let ids = Provider::ALL.map(Provider::id).join(", ");
            problem(format!("SALMOS_PROVIDER is one of {ids}"))
        })?,
        (None, Some(url)) => Provider::of_address(url),
        (None, None) => {
            let mut with_page = Provider::ALL.into_iter().filter(|it| *it != Provider::OwnServer);
            with_page.find(|it| variable(key_variable(*it)).is_some()).ok_or_else(|| {
                problem(
                    "--brain http needs ANTHROPIC_API_KEY, OPENAI_API_KEY or GEMINI_API_KEY, or \
                     SALMOS_BRAIN_URL and SALMOS_MODEL for another server. Start SalmOS without it \
                     to choose an agent in Settings"
                        .into(),
                )
            })?
        }
    };

    let mut config = new_config(provider);
    let key = if let Some(url) = url {
        config.base_url = url;
        // Nobody knows the names there, and the key of a provider must not go to another server.
        (config.architect_model, config.bouncer_model) = Default::default();
        variable("SALMOS_BRAIN_KEY")
    } else {
        let name = key_variable(provider);
        let key = variable(name);
        if key.is_none() && provider != Provider::OwnServer {
            return Err(problem(format!("SALMOS_PROVIDER={} needs {name}", provider.id())));
        }
        key
    };
    config.key = Arc::new(move || Ok(key.clone()));

    if let Some(model) = variable("SALMOS_MODEL") {
        config.architect_model = model;
    }
    if let Some(model) = variable("SALMOS_BOUNCER_MODEL") {
        config.bouncer_model = model;
    }
    if config.architect_model.is_empty() {
        return Err(problem(
            "another server also needs SALMOS_MODEL, the name of a model on it".into(),
        ));
    }
    if config.bouncer_model.is_empty() {
        config.bouncer_model = config.architect_model.clone();
    }
    let effort = |name: &str| match variable(name) {
        Some(effort) if !provider.efforts().contains(&effort.as_str()) => {
            Err(problem(format!("{name} is one of {}", provider.efforts().join(", "))))
        }
        effort => Ok(effort.unwrap_or_default()),
    };
    config.architect_effort = effort("SALMOS_EFFORT")?;
    config.bouncer_effort = effort("SALMOS_BOUNCER_EFFORT")?;
    Ok(config)
}

/// The gateway sends the history as real tool calls, so the text must not repeat it.
fn render_without_history(request: &AgentRequest) -> String {
    prompt::render_request(&AgentRequest { history: Vec::new(), ..request.clone() })
}

#[cfg(test)]
mod tests;
