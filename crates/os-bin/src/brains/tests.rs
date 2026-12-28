//! Tests for how the agent is connected from environment variables or from the settings.

use super::*;

fn from(variables: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> {
    let variables: Vec<_> =
        variables.iter().map(|(name, value)| (name.to_string(), value.to_string())).collect();
    move |name| variables.iter().find(|(known, _)| known == name).map(|(_, value)| value.clone())
}

fn key(config: &GatewayConfig) -> Option<String> {
    (config.key)().unwrap()
}

#[test]
fn a_key_is_enough_for_anthropic() {
    let variables = from(&[("ANTHROPIC_API_KEY", "secret"), ("SALMOS_MODEL", "big")]);
    let config = from_environment(variables).unwrap();
    assert_eq!((config.provider, key(&config)), (Provider::Anthropic, Some("secret".into())));
    assert_eq!(config.architect_model, "big");
    assert_ne!(config.bouncer_model, "big");
    assert!(!config.system_prompt.is_empty());
}

#[test]
fn another_server_wins_and_uses_one_model_for_both_tiers() {
    let config = from_environment(from(&[
        ("ANTHROPIC_API_KEY", "secret"),
        ("SALMOS_BRAIN_URL", "http://localhost:11434/v1"),
        ("SALMOS_MODEL", "qwen"),
    ]))
    .unwrap();
    assert_eq!(config.provider, Provider::OwnServer);
    assert_eq!(key(&config), None, "the key of Anthropic must not go to another server");
    let models = (config.architect_model.as_str(), config.bouncer_model.as_str());
    assert_eq!(models, ("qwen", "qwen"));
}

#[test]
fn a_missing_variable_is_named() {
    let error = |variables| from_environment(from(variables)).unwrap_err().to_string();
    assert!(error(&[]).contains("ANTHROPIC_API_KEY"));
    assert!(error(&[("SALMOS_BRAIN_URL", "http://localhost")]).contains("SALMOS_MODEL"));
}

#[test]
fn the_settings_need_a_key_and_every_provider_gets_only_its_own() {
    let folder = tempfile::tempdir().unwrap();
    let keys = Arc::new(Keys::in_file(folder.path().join("keys.json")));
    let settings = |provider: &str| AgentSettings {
        provider: provider.into(),
        address: "http://localhost:1/v1".into(),
        ..AgentSettings::default()
    };
    let both = [("ANTHROPIC_API_KEY", "from outside"), ("OPENAI_API_KEY", "from outside")];
    assert!(chosen(&settings(""), &keys, from(&both)).is_none(), "nobody chose one");
    assert!(chosen(&settings("gemini"), &keys, from(&both)).is_none(), "it has no key");

    keys.keep("anthropic", "mine").unwrap();
    let claude = chosen(&settings("anthropic"), &keys, from(&both)).unwrap();
    assert_eq!(key(&claude), Some("mine".into()));
    assert_eq!(claude.base_url, Provider::Anthropic.base_url(), "the address is only for `own`");
    let openai = chosen(&settings("openai"), &keys, from(&both)).unwrap();
    assert_eq!(key(&openai), Some("from outside".into()));

    assert!(chosen(&settings("own"), &keys, from(&both)).is_none(), "it has no model");
    let own = AgentSettings { large_model: "qwen".into(), ..settings("own") };
    let own = chosen(&own, &keys, from(&both)).unwrap();
    assert_eq!((key(&own), own.bouncer_model.as_str()), (None, "qwen"));
}
