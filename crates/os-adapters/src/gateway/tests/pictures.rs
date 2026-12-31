//! Pictures in the results of tools, in the JSON of each provider.

use std::sync::Arc;

use os_core::PictureForModel;

use super::server::{brain, serve};
use super::*;
use crate::gateway::conversation::from_history;
use crate::gateway::pictures;

/// Two calls, and the first one shows a photo.
fn history() -> Vec<(ToolCall, ToolResult)> {
    let photo = PictureForModel {
        name: "a.jpg".into(),
        w: 1,
        h: 1,
        kind: "image/jpeg".into(),
        data: "QQ==".into(),
    };
    let mut result = ToolResult::ok("see");
    result.pictures = vec![Arc::new(photo)];
    vec![(inspect("notes"), result), (inspect("todo"), ToolResult::ok("hi"))]
}

fn seen(provider: Provider) -> Vec<Value> {
    from_history(provider, &request(history()), "Hello".into()).unwrap()
}

#[test]
fn after_a_no_from_the_server_the_question_goes_again_without_pictures() {
    let answer = json!({ "choices": [{ "finish_reason": "stop", "message": {
        "role": "assistant", "content": "I can't see it."
    } }] });
    let refusal = json!({ "error": { "message": "This model does not support image input" } });
    let (url, server) = serve(vec![("400 Bad Request", refusal), ("200 OK", answer)]);
    let mut brain = brain(Provider::OwnServer, url);
    let reply = ToolCall::Reply { text: "I can't see it.".into() };
    assert_eq!(brain.reason(&request(history()), &mut |_| {}), Ok(vec![reply]));
    let asked: Vec<String> = server.join().unwrap().iter().map(|it| it.body.to_string()).collect();
    assert!(asked[0].contains("QQ==") && !asked[1].contains("QQ=="));
}

#[test]
fn a_result_shows_a_picture_after_its_name() {
    let messages = seen(Provider::Anthropic);
    assert_eq!(
        messages[2]["content"][0]["content"],
        json!([
            { "type": "text", "text": "see" },
            { "type": "text", "text": "a.jpg" },
            { "type": "image", "source": { "type": "base64", "media_type": "image/jpeg", "data": "QQ==" } }
        ])
    );
    let messages = seen(Provider::OpenAi);
    let result = messages.iter().find(|it| it["type"] == "function_call_output").unwrap();
    assert_eq!(
        result["output"],
        json!([
            { "type": "input_text", "text": "see" },
            { "type": "input_text", "text": "a.jpg" },
            { "type": "input_image", "image_url": "data:image/jpeg;base64,QQ==", "detail": "high" }
        ])
    );
}

#[test]
fn the_chat_format_has_the_picture_in_a_message_after_the_result() {
    let messages = seen(Provider::OwnServer);
    let at = messages.iter().position(|it| it["role"] == "tool").unwrap();
    assert_eq!(messages[at]["content"], "see");
    let shown = &messages[at + 1];
    assert_eq!(shown["role"], "user");
    let picture = shown["content"].as_array().unwrap().last().unwrap();
    assert_eq!(picture["image_url"]["url"], "data:image/jpeg;base64,QQ==");
}

#[test]
fn a_model_that_refuses_pictures_gets_words_instead() {
    for provider in [Provider::Anthropic, Provider::OpenAi, Provider::OwnServer] {
        let mut messages = seen(provider);
        assert!(pictures::take_out(provider, &mut messages));
        let text = json!(messages).to_string();
        assert!(!text.contains("QQ==") && text.contains("can't see pictures"), "{text}");
        assert!(!pictures::take_out(provider, &mut messages), "there are none left");
    }
    assert!(pictures::is_refused("HTTP 400: image input is not supported"));
    assert!(!pictures::is_refused("HTTP 429: too many requests"));
    assert!(!pictures::is_refused("no answer about the image"));
}
