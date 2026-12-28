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
    assert!(error(&[("SALMOS_PROVIDER", "own")]).contains("SALMOS_MODEL"));
    assert!(error(&[("SALMOS_PROVIDER", "gemini")]).contains("GEMINI_API_KEY"));
    assert!(error(&[("SALMOS_PROVIDER", "azure")]).contains("anthropic, openai, gemini, own"));
}

#[test]
fn every_provider_can_be_chosen_by_its_key_or_by_its_name() {
    let of = |variables| from_environment(from(variables)).unwrap();
    assert_eq!(of(&[("OPENAI_API_KEY", "o")]).provider, Provider::OpenAi);
    assert_eq!(of(&[("GEMINI_API_KEY", "g")]).provider, Provider::Gemini);
    let all = [("ANTHROPIC_API_KEY", "a"), ("OPENAI_API_KEY", "o"), ("GEMINI_API_KEY", "g")];
    assert_eq!(of(&all).provider, Provider::Anthropic);
    let named = from_environment(from(&[&all[..], &[("SALMOS_PROVIDER", "gemini")]].concat()));
    let named = named.unwrap();
    assert_eq!((named.provider, key(&named)), (Provider::Gemini, Some("g".into())));
    assert_eq!(named.base_url, Provider::Gemini.base_url());
}

const AZURE: &str = "https://my-resource.openai.azure.com/openai/v1";

#[test]
fn azure_is_known_by_its_address_and_has_the_models_of_the_person() {
    let azure = [
        ("OPENAI_API_KEY", "not for Azure"),
        ("SALMOS_BRAIN_URL", AZURE),
        ("SALMOS_BRAIN_KEY", "secret"),
        ("SALMOS_MODEL", "my-large"),
    ];
    let config = from_environment(from(&azure)).unwrap();
    assert_eq!((config.provider, config.base_url.as_str()), (Provider::OpenAi, AZURE));
    assert_eq!(key(&config), Some("secret".into()));
    assert_eq!(
        (config.architect_model.as_str(), config.bouncer_model.as_str()),
        ("my-large", "my-large")
    );

    let more = [("SALMOS_PROVIDER", "own"), ("SALMOS_BOUNCER_MODEL", "my-small")];
    let chat = from_environment(from(&[&azure[..], &more].concat())).unwrap();
    assert_eq!((chat.provider, chat.bouncer_model.as_str()), (Provider::OwnServer, "my-small"));
}

#[test]
fn each_model_has_an_effort_that_its_provider_knows() {
    let with = |large: &str, small: &str| {
        from_environment(from(&[
            ("ANTHROPIC_API_KEY", "secret"),
            ("SALMOS_EFFORT", large),
            ("SALMOS_BOUNCER_EFFORT", small),
        ]))
    };
    let config = with("high", "low").unwrap();
    assert_eq!((config.architect_effort.as_str(), config.bouncer_effort.as_str()), ("high", "low"));
    let error = with("high", "minimal").unwrap_err().to_string();
    assert!(error.contains("SALMOS_BOUNCER_EFFORT is one of low, medium"), "{error}");
}

#[test]
fn the_settings_can_have_azure_in_two_places() {
    let folder = tempfile::tempdir().unwrap();
    let keys = Arc::new(Keys::in_file(folder.path().join("keys.json")));
    let outside = [("OPENAI_API_KEY", "not for Azure")];
    let settings = |provider: &str| AgentSettings {
        provider: provider.into(),
        address: AZURE.into(),
        large_model: "my-large".into(),
        large_effort: "high".into(),
        small_effort: "none".into(),
        ..AgentSettings::default()
    };
    assert!(chosen(&settings("openai"), &keys, from(&outside)).is_none(), "Azure has other keys");
    keys.keep("openai", "not for Azure").unwrap();
    assert!(chosen(&settings("openai"), &keys, from(&outside)).is_none(), "nor is the saved one");
    for provider in ["openai", "own"] {
        keys.keep(&format!("{provider}@https://my-resource.openai.azure.com"), "secret").unwrap();
        let config = chosen(&settings(provider), &keys, from(&outside)).unwrap();
        assert_eq!((config.provider, config.base_url.as_str()), (Provider::OpenAi, AZURE));
        assert_eq!(
            (key(&config), config.architect_model.as_str()),
            (Some("secret".into()), "my-large")
        );
        let efforts = (config.architect_effort.as_str(), config.bouncer_effort.as_str());
        assert_eq!(efforts, ("high", "none"));
    }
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
    assert_eq!(claude.base_url, Provider::Anthropic.base_url(), "it has only one address");
    let openai = AgentSettings { address: String::new(), ..settings("openai") };
    let openai = chosen(&openai, &keys, from(&both)).unwrap();
    assert_eq!(openai.base_url, Provider::OpenAi.base_url());
    assert_eq!(key(&openai), Some("from outside".into()));
    let address = "https://api.openai.com/v1/".into();
    let same = AgentSettings { address, ..settings("openai") };
    let same = chosen(&same, &keys, from(&both)).unwrap();
    assert_eq!(key(&same), Some("from outside".into()), "it is the same server");

    assert!(chosen(&settings("own"), &keys, from(&both)).is_none(), "it has no model");
    let own = AgentSettings { large_model: "qwen".into(), ..settings("own") };
    let own = chosen(&own, &keys, from(&both)).unwrap();
    assert_eq!((key(&own), own.bouncer_model.as_str()), (None, "qwen"));
}

#[test]
fn a_saved_key_never_goes_to_another_server() {
    let folder = tempfile::tempdir().unwrap();
    let keys = Arc::new(Keys::in_file(folder.path().join("keys.json")));
    keys.keep("own", "for Ollama").unwrap();
    keys.keep("own@https://one.example", "for one").unwrap();
    for (address, expected) in [
        ("http://localhost:11434/v1", Some("for Ollama")),
        ("https://one.example/v1", Some("for one")),
        ("https://one.example/other", Some("for one")),
        ("http://one.example/v1", None),
        ("https://two.example/v1", None),
    ] {
        let settings = AgentSettings {
            provider: "own".into(),
            address: address.into(),
            large_model: "qwen".into(),
            ..AgentSettings::default()
        };
        let config = chosen(&settings, &keys, from(&[])).unwrap();
        assert_eq!(key(&config).as_deref(), expected, "{address}");
    }
}
