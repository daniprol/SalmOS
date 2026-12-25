//! Whole questions and answers with a tiny server on this computer.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::thread::{self, JoinHandle};

use super::*;

/// One request as the server saw it. The header names are in lower case.
struct Seen {
    head: String,
    body: Value,
}

/// Gives one of the answers to each request, in order. Joining it returns the requests. The
/// status can have more headers after a line break.
fn serve(answers: Vec<(&'static str, Value)>) -> (String, JoinHandle<Vec<Seen>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let server = thread::spawn(move || {
        answers
            .into_iter()
            .map(|(status, answer)| respond(listener.accept().unwrap().0, status, &answer))
            .collect()
    });
    (url, server)
}

fn respond(mut stream: TcpStream, status: &str, answer: &Value) -> Seen {
    let mut reader = BufReader::new(stream.try_clone().unwrap());
    let mut head = String::new();
    while !head.ends_with("\r\n\r\n") {
        assert_ne!(reader.read_line(&mut head).unwrap(), 0, "the request ended early");
    }
    let head = head.to_lowercase();
    let length = head.lines().find_map(|line| line.strip_prefix("content-length: "));
    let mut body = vec![0; length.map_or(0, |length| length.parse().unwrap())];
    reader.read_exact(&mut body).unwrap();

    let answer = answer.to_string();
    let length = answer.len();
    write!(
        stream,
        "HTTP/1.1 {status}\r\ncontent-length: {length}\r\nconnection: close\r\n\r\n{answer}"
    )
    .unwrap();
    Seen { head, body: serde_json::from_slice(&body).unwrap_or_default() }
}

fn brain(provider: Provider, base_url: String) -> Gateway {
    let mut brain = Gateway::new(GatewayConfig { base_url, ..config(provider) });
    brain.transport.first_pause = Duration::ZERO;
    brain
}

fn anthropic_calls(calls: Value) -> Value {
    let mut content = vec![json!({ "type": "thinking", "thinking": "", "signature": "abc" })];
    content.extend(calls.as_array().unwrap().iter().cloned());
    json!({ "stop_reason": "tool_use", "content": content })
}

fn anthropic_text(text: &str) -> Value {
    json!({ "stop_reason": "end_turn", "content": [{ "type": "text", "text": text }] })
}

#[test]
fn anthropic_waits_when_busy_and_then_finishes_a_task() {
    let look = anthropic_calls(json!([
        { "type": "tool_use", "id": "toolu_1", "name": "inspect_ui", "input": { "window_id": "a" } },
        { "type": "tool_use", "id": "toolu_2", "name": "inspect_ui", "input": { "window_id": "b" } }
    ]));
    let (url, server) = serve(vec![
        ("429 Too Many Requests", json!({ "error": { "message": "slow down" } })),
        ("529 Overloaded", json!({})),
        ("200 OK", look.clone()),
        ("200 OK", anthropic_text("Done.")),
    ]);
    let mut brain = brain(Provider::Anthropic, url);

    let calls = brain.reason(&request(vec![]), &mut |_| {}).unwrap();
    assert_eq!(calls, [inspect("a"), inspect("b")]);
    let results = [ToolResult::ok("A"), ToolResult::error("gone")];
    let mut second = request(calls.into_iter().zip(results).collect());
    second.state = json!({ "text": "changed meanwhile" });
    let reply = ToolCall::Reply { text: "Done.".into() };
    assert_eq!(brain.reason(&second, &mut |_| {}), Ok(vec![reply]));

    let seen = server.join().unwrap();
    assert!(seen[0].head.starts_with("post /v1/messages "), "{}", seen[0].head);
    assert!(seen[0].head.contains("x-api-key: sk-secret\r\n"));
    assert!(seen[0].head.contains("anthropic-version: 2026-10-21\r\n"));
    // The conversation only grows: the first message is the same although the state changed.
    let (first, last) = (&seen[2].body["messages"], &seen[3].body["messages"]);
    assert_eq!(first[0], last[0]);
    assert_eq!(last[1]["content"], look["content"]);
    assert_eq!(last[2]["content"][0]["tool_use_id"], "toolu_1");
    assert_eq!(last[2]["content"][1]["is_error"], true);
    assert_eq!(last.as_array().unwrap().len(), 3);
}

#[test]
fn the_gateway_waits_as_long_as_the_server_asks() {
    let answer = json!({ "choices": [{ "finish_reason": "tool_calls", "message": {
        "role": "assistant", "content": null, "tool_calls": [{
            "id": "c1", "type": "function",
            "function": { "name": "run_command", "arguments": "{\"command\":\"ls\"}" }
        }]
    } }] });
    let (url, server) =
        serve(vec![("429 Too Many Requests\r\nretry-after: 0", json!({})), ("200 OK", answer)]);
    let mut brain = brain(Provider::OwnServer, url);
    // Our own pause would be too long to try again at all.
    brain.transport.first_pause = Duration::from_secs(3600);
    let calls = brain.reason(&request(vec![]), &mut |_| {}).unwrap();
    assert_eq!(calls, [ToolCall::RunCommand { command: "ls".into() }]);

    let seen = server.join().unwrap();
    assert!(seen[1].head.starts_with("post /chat/completions "), "{}", seen[1].head);
    assert!(seen[1].head.contains("authorization: bearer sk-secret\r\n"));
}

#[test]
fn an_invalid_call_goes_back_to_the_model_and_nothing_runs() {
    let mixed = anthropic_calls(json!([
        { "type": "tool_use", "id": "t1", "name": "inspect_ui", "input": {} },
        { "type": "tool_use", "id": "t2", "name": "open_door", "input": {} }
    ]));
    let good = anthropic_calls(json!([
        { "type": "tool_use", "id": "t3", "name": "inspect_ui", "input": { "window_id": "a" } }
    ]));
    let (url, server) = serve(vec![("200 OK", mixed), ("200 OK", good)]);
    let calls = brain(Provider::Anthropic, url).reason(&request(vec![]), &mut |_| {}).unwrap();
    assert_eq!(calls, [inspect("a")]);

    let seen = server.join().unwrap();
    let results = &seen[1].body["messages"][2]["content"];
    assert!(results[0]["content"].as_str().unwrap().starts_with("Not run"));
    assert!(results[1]["content"].as_str().unwrap().contains("unknown variant `open_door`"));
}

#[test]
fn a_model_that_never_learns_ends_the_task() {
    let bad = anthropic_calls(json!([
        { "type": "tool_use", "id": "t1", "name": "open_door", "input": {} }
    ]));
    let (url, server) = serve(vec![("200 OK", bad); MAX_CORRECTIONS + 1]);
    let error = brain(Provider::Anthropic, url).reason(&request(vec![]), &mut |_| {}).unwrap_err();
    assert!(error.to_string().contains("keeps sending invalid tool calls"), "{error}");
    server.join().unwrap();
}

#[test]
fn a_rejected_request_is_not_repeated_and_the_error_hides_the_key() {
    let answer = json!({ "error": { "message": "invalid x-api-key: sk-secret" } });
    let (url, server) = serve(vec![("401 Unauthorized", answer)]);
    let error = brain(Provider::Anthropic, url).reason(&request(vec![]), &mut |_| {}).unwrap_err();
    assert_eq!(error, OsError::Brain("HTTP 401: invalid x-api-key: (hidden)".into()));
    assert_eq!(server.join().unwrap().len(), 1);
}

#[test]
fn a_very_long_pause_is_an_error_instead() {
    let answer = json!({ "error": { "message": "monthly limit" } });
    let (url, server) = serve(vec![("429 Too Many Requests\r\nretry-after: 86400", answer)]);
    let error = brain(Provider::Anthropic, url).reason(&request(vec![]), &mut |_| {}).unwrap_err();
    assert_eq!(error, OsError::Brain("HTTP 429: monthly limit".into()));
    server.join().unwrap();
}

#[test]
fn the_bouncer_decides_once_and_ignores_when_in_doubt() {
    let hint = r#"{"decision":"SHOW_GHOST_HINT","label":"Plan","msg_type":"plan","prompt":""}"#;
    let (url, server) = serve(vec![
        ("200 OK", anthropic_text(hint)),
        ("200 OK", anthropic_text("no idea")),
        ("529 Overloaded", json!({})),
    ]);
    let mut brain = brain(Provider::Anthropic, url);
    let state = json!({ "text": "TODO" });
    assert!(matches!(
        brain.classify_event(&event(), &state),
        BouncerDecision::ShowGhostHint { label, .. } if label == "Plan"
    ));
    assert_eq!(brain.classify_event(&event(), &state), BouncerDecision::Ignore);
    assert_eq!(brain.classify_event(&event(), &state), BouncerDecision::Ignore);

    let seen = server.join().unwrap();
    let question = seen[0].body["messages"][0]["content"].as_str().unwrap();
    let question: Value = serde_json::from_str(question).unwrap();
    assert_eq!(question["state"], state);
    assert_eq!(question["event"]["message"]["msg_type"], "type");
}

#[test]
fn every_call_is_counted_also_when_it_fails() {
    let mut answer = anthropic_text("Done.");
    answer["model"] = json!("claude-opus-5-6");
    answer["usage"] = json!({ "input_tokens": 1000, "output_tokens": 100 });
    let mut cut_off = answer.clone();
    cut_off["stop_reason"] = json!("max_tokens");
    let (url, server) = serve(vec![
        ("200 OK", answer),
        ("200 OK", cut_off),
        ("400 Bad Request", json!({ "error": { "message": "no" } })),
    ]);
    let mut brain = brain(Provider::Anthropic, url);
    // The fake server is on this computer, where models are free.
    brain.config.base_url = Provider::Anthropic.base_url().into();
    brain.reason(&request(vec![]), &mut |_| {}).unwrap();
    brain.reason(&request(vec![]), &mut |_| {}).unwrap_err();
    brain.reason(&request(vec![]), &mut |_| {}).unwrap_err();
    server.join().unwrap();

    let usage = brain.take_usage();
    let seen: Vec<_> = usage.iter().map(|it| (it.status, it.input_tokens, it.cost_usd)).collect();
    let price = Some(0.006);
    assert_eq!(
        seen,
        [
            (CallStatus::Ok, 1000, price),
            (CallStatus::Error, 1000, price),
            (CallStatus::Error, 0, Some(0.0))
        ]
    );
    assert_eq!((usage[0].provider.as_str(), usage[0].tier), ("anthropic", Tier::Architect));
    assert_eq!(brain.take_usage(), []);
}

#[test]
fn a_lost_answer_may_have_cost_something() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let mut brain = brain(Provider::OwnServer, url);
    brain.config.timeout = Duration::from_millis(50);
    brain.reason(&request(vec![]), &mut |_| {}).unwrap_err();
    assert_eq!(brain.take_usage()[0].cost_usd, None);

    drop(listener);
    brain.reason(&request(vec![]), &mut |_| {}).unwrap_err();
    assert_eq!(brain.take_usage()[0].cost_usd, Some(0.0), "nobody was there");
}

#[test]
fn a_task_with_a_small_budget_gets_the_small_model() {
    let (url, server) = serve(vec![("200 OK", anthropic_text("Done."))]);
    let small = AgentRequest { small_model: true, ..request(vec![]) };
    brain(Provider::Anthropic, url).reason(&small, &mut |_| {}).unwrap();
    assert_eq!(server.join().unwrap()[0].body["model"], "small");
}

#[test]
fn a_check_asks_for_the_model_and_names_the_problem() {
    let (url, server) = serve(vec![
        ("200 OK", json!({ "id": "large" })),
        ("200 OK", json!({ "id": "small" })),
        ("401 Unauthorized", json!({ "error": { "message": "bad key sk-secret" } })),
    ]);
    let mut brain = brain(Provider::Anthropic, url);
    assert_eq!(brain.check(), Ok(()));
    assert_eq!(brain.check(), Err(OsError::Brain("HTTP 401: bad key (hidden)".into())));
    let seen = server.join().unwrap();
    assert!(seen[0].head.starts_with("get /v1/models/large "), "{}", seen[0].head);
    assert!(seen[1].head.starts_with("get /v1/models/small "), "{}", seen[1].head);
    assert_eq!(brain.take_usage(), [], "a check costs nothing");
}
