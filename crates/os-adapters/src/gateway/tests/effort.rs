//! How much each model thinks, and Azure, which has the models of OpenAI at an address of its own.

use super::server::{brain, serve};
use super::*;

/// The effort and the longest answer in a question to the large model, and in one about an event.
fn asked(config: &GatewayConfig) -> [(Value, Value); 2] {
    let (effort, room) = match config.provider {
        Provider::Anthropic => ("/output_config/effort", "/max_tokens"),
        Provider::OpenAi => ("/reasoning/effort", "/max_output_tokens"),
        Provider::Gemini | Provider::OwnServer => ("/reasoning_effort", "/max_tokens"),
    };
    let (model, chosen) = config.worker(false);
    let large = config.provider.architect_body(config, model, chosen, &[]);
    [large, config.provider.bouncer_body(config, "an event")].map(|body| {
        let field = |place: &str| body.pointer(place).cloned().unwrap_or_default();
        (field(effort), field(room))
    })
}

#[test]
fn nobody_has_to_choose_an_effort() {
    for (provider, large, small) in [
        (Provider::Anthropic, json!("medium"), json!("low")),
        (Provider::OpenAi, json!("medium"), json!("low")),
        (Provider::Gemini, Value::Null, json!("low")),
        // Many servers at home don't know the word.
        (Provider::OwnServer, Value::Null, Value::Null),
    ] {
        let usual = [(large, json!(16_000)), (small, json!(1024))];
        assert_eq!(asked(&config(provider)), usual, "{provider:?}");
    }
}

#[test]
fn each_model_has_an_effort_of_its_own_and_more_room_for_more_of_it() {
    for provider in Provider::ALL {
        let config = GatewayConfig {
            architect_effort: "xhigh".into(),
            bouncer_effort: "high".into(),
            ..config(provider)
        };
        let room = if provider == Provider::OwnServer { 16_000 } else { 64_000 };
        let chosen = [(json!("xhigh"), json!(room)), (json!("high"), json!(16_000))];
        assert_eq!(asked(&config), chosen, "{provider:?}");
        assert_eq!(config.worker(true), ("small", Some("high")), "also when it works on a request");
    }
}

#[test]
fn an_address_says_which_format_its_server_wants() {
    for (address, provider) in [
        ("https://my-resource.openai.azure.com/openai/v1", Provider::OpenAi),
        ("https://my-resource.services.ai.azure.com/openai/v1/", Provider::OpenAi),
        (" https://MY-RESOURCE.OpenAI.Azure.com/openai/v1 ", Provider::OpenAi),
        ("https://api.openai.com/v1", Provider::OpenAi),
        ("https://my-resource.openai.azure.com/other", Provider::OwnServer),
        ("https://openai.azure.com.evil.example/openai/v1", Provider::OwnServer),
        ("http://localhost:11434/v1", Provider::OwnServer),
        ("", Provider::OwnServer),
    ] {
        assert_eq!(Provider::of_address(address), provider, "{address}");
    }
}

#[test]
fn a_check_does_not_ask_azure_for_a_model() {
    let (url, server) = serve(vec![("200 OK", json!({ "data": [] }))]);
    assert_eq!(brain(Provider::OpenAi, url).check(), Ok(()));
    let seen = server.join().unwrap();
    assert!(seen[0].head.starts_with("get /models "), "{}", seen[0].head);
}
