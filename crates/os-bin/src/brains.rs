//! Connects the brain that `--brain` chose.

use std::sync::mpsc::Receiver;

use os_adapters::brain_http::{HttpBrain, HttpBrainConfig, Provider};
use os_adapters::brain_stdio::StdioBrain;
use os_core::{AgentRequest, Brain, OsError};
use os_engine::harness::{DemoBrain, RecordingBrain, ReplayBrain, prompt};

use crate::options::{BrainChoice, Options};

/// `answers` are the lines from stdin that answer the stdio brain's questions.
pub fn connect(
    options: &Options,
    answers: Receiver<String>,
) -> Result<Option<Box<dyn Brain>>, OsError> {
    let brain: Box<dyn Brain> = match &options.brain {
        BrainChoice::None => return Ok(None),
        BrainChoice::Demo => Box::new(DemoBrain::default()),
        BrainChoice::Stdio => Box::new(StdioBrain::new(Box::new(std::io::stdout()), answers)),
        BrainChoice::Http => {
            let config = http_config(|name| std::env::var(name).ok().filter(|it| !it.is_empty()))?;
            Box::new(HttpBrain::new(config))
        }
        BrainChoice::Replay(path) => Box::new(ReplayBrain::from_file(path)?),
    };
    Ok(Some(match &options.record_brain {
        Some(path) => Box::new(RecordingBrain::new(brain, path)?),
        None => brain,
    }))
}

/// Which server to ask, from the environment variables that `--help` describes.
fn http_config(variable: impl Fn(&str) -> Option<String>) -> Result<HttpBrainConfig, OsError> {
    let missing = |text: &str| OsError::Brain(text.into());
    let mut config = HttpBrainConfig {
        system_prompt: prompt::system_prompt(),
        bouncer_prompt: prompt::bouncer_prompt(),
        tools: prompt::tool_schemas(),
        render: render_without_history,
        ..HttpBrainConfig::default()
    };
    let model = variable("SALMOS_MODEL");
    if let Some(url) = variable("SALMOS_BRAIN_URL") {
        let model = model.ok_or_else(|| {
            missing("SALMOS_BRAIN_URL also needs SALMOS_MODEL, the name of a model on that server")
        })?;
        config.provider = Provider::OpenAiCompatible;
        config.base_url = url;
        config.api_key = variable("SALMOS_BRAIN_KEY");
        config.bouncer_model = model.clone();
        config.architect_model = model;
    } else if let Some(key) = variable("ANTHROPIC_API_KEY") {
        config.api_key = Some(key);
        config.architect_model = model.unwrap_or(config.architect_model);
    } else {
        return Err(missing(
            "--brain http needs ANTHROPIC_API_KEY, or SALMOS_BRAIN_URL and SALMOS_MODEL for \
             another server. Without a key, try --brain demo",
        ));
    }
    config.bouncer_model = variable("SALMOS_BOUNCER_MODEL").unwrap_or(config.bouncer_model);
    Ok(config)
}

/// The HTTP brain sends the history as real tool calls, so the text must not repeat it.
fn render_without_history(request: &AgentRequest) -> String {
    prompt::render_request(&AgentRequest { history: Vec::new(), ..request.clone() })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config(variables: &[(&str, &str)]) -> Result<HttpBrainConfig, OsError> {
        http_config(|name| {
            let found = variables.iter().find(|(known, _)| *known == name);
            found.map(|(_, value)| value.to_string())
        })
    }

    #[test]
    fn a_key_is_enough_for_anthropic() {
        let config = config(&[("ANTHROPIC_API_KEY", "secret"), ("SALMOS_MODEL", "big")]).unwrap();
        assert_eq!(config.provider, Provider::Anthropic);
        assert_eq!(config.architect_model, "big");
        assert_ne!(config.bouncer_model, "big");
        assert!(!config.system_prompt.is_empty());
    }

    #[test]
    fn another_server_wins_and_uses_one_model_for_both_tiers() {
        let local = [
            ("ANTHROPIC_API_KEY", "secret"),
            ("SALMOS_BRAIN_URL", "http://localhost:11434/v1"),
            ("SALMOS_MODEL", "qwen"),
        ];
        let config = config(&local).unwrap();
        assert_eq!(config.provider, Provider::OpenAiCompatible);
        assert_eq!(config.api_key, None, "the key of Anthropic must not go to another server");
        assert_eq!(
            (config.architect_model.as_str(), config.bouncer_model.as_str()),
            ("qwen", "qwen")
        );
    }

    #[test]
    fn a_missing_setting_is_named() {
        let error = |variables| config(variables).unwrap_err().to_string();
        assert!(error(&[]).contains("ANTHROPIC_API_KEY"));
        assert!(error(&[("SALMOS_BRAIN_URL", "http://localhost")]).contains("SALMOS_MODEL"));
    }
}
