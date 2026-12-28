//! How much each model thinks, and Azure, which has the models of OpenAI at an address of its own.

use super::ideas::Question;
use super::server::{brain, serve};
use super::*;

/// The effort and the longest answer in a request to the large model, and in the questions for ideas for a
/// window and for a letter.
fn asked(config: &GatewayConfig) -> [(Value, Value); 3] {
    let (effort, room) = match config.provider {
        Provider::Anthropic => ("/output_config/effort", "/max_tokens"),
        Provider::OpenAi => ("/reasoning/effort", "/max_output_tokens"),
        Provider::Gemini | Provider::OwnServer => ("/reasoning_effort", "/max_tokens"),
    };
    let (model, chosen) = config.worker(false);
    let large = config.provider.architect_body(config, model, chosen, &[]);
    let ideas =
        |about| config.provider.ideas_body(config, &Question::new(config, about, &json!({})));
    [large, ideas(IdeasAbout::Window), ideas(IdeasAbout::Letter)].map(|body| {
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
        let ideas = [(small.clone(), json!(16_000)), (small, json!(1024))];
        let usual = [vec![(large, json!(16_000))], ideas.to_vec()].concat();
        assert_eq!(asked(&config(provider)).to_vec(), usual, "{provider:?}");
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
        let [large, window, letter] = asked(&config);
        assert_eq!(large, (json!("xhigh"), json!(room)), "{provider:?}");
        assert_eq!(letter, (json!("high"), json!(16_000)), "{provider:?}");
        let quick = if provider == Provider::OwnServer { Value::Null } else { json!("low") };
        assert_eq!(window.0, quick, "the person waits, so {provider:?} thinks little");
        assert_eq!(config.worker(true), ("small", Some("high")), "also when it works on a request");
    }
}

#[test]
fn a_large_model_that_should_not_think_does_not_think_about_ideas_either() {
    let config = GatewayConfig { architect_effort: "none".into(), ..config(Provider::OpenAi) };
    assert_eq!(asked(&config)[1].0, "none");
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
