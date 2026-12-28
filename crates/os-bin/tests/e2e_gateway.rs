//! The way from an empty SalmOS to an answer of a language model, with the real program and a fake
//! provider on this computer. No test needs a network or a key.

use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::path::Path;
use std::process::{Command, Output};
use std::sync::{Arc, Mutex};
use std::thread;

use serde_json::{Value, json};
use tempfile::TempDir;

const KEY: &str = "sk-very-secret";

/// Everything that the provider got: the head of each request in lower case, and its body.
type Requests = Arc<Mutex<Vec<(String, Value)>>>;

/// Speaks the chat format of OpenAI. Its model writes `text` in the open note and is done.
fn provider(text: &'static str) -> (String, Requests) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}/v1", listener.local_addr().unwrap());
    let requests = Requests::default();
    let seen = requests.clone();
    thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut head = String::new();
            while !head.ends_with("\r\n\r\n") {
                assert_ne!(reader.read_line(&mut head).unwrap(), 0, "the request ended early");
            }
            let head = head.to_lowercase();
            let length = head.lines().find_map(|line| line.strip_prefix("content-length: "));
            let mut body = vec![0; length.map_or(0, |length| length.parse().unwrap())];
            reader.read_exact(&mut body).unwrap();
            let body: Value = serde_json::from_slice(&body).unwrap_or_default();
            let is_new =
                body.pointer("/messages/1").is_some() && body.pointer("/messages/2").is_none();
            let arguments = json!({
                "window_id": "notes", "msg_type": "body", "payload": { "value": text }
            });
            let write = json!({ "content": null, "tool_calls": [{
                "id": "call_1", "type": "function",
                "function": { "name": "send_message", "arguments": arguments.to_string() }
            }] });
            let message = if is_new { write } else { json!({ "content": "Done." }) };
            seen.lock().unwrap().push((head, body));
            let answer = json!({
                "model": "qwen",
                "choices": [{ "finish_reason": "stop", "message": message }],
                "usage": { "prompt_tokens": 1200, "completion_tokens": 30, "total_tokens": 1230 }
            })
            .to_string();
            let length = answer.len();
            write!(
                stream,
                "HTTP/1.1 200 OK\r\ncontent-length: {length}\r\nconnection: close\r\n\r\n{answer}"
            )
            .unwrap();
        }
    });
    (address, requests)
}

fn salmos(folder: &TempDir, flags: &[&str], commands: &[&str]) -> Output {
    let mut program = Command::new(env!("CARGO_BIN_EXE_salmos"));
    program.current_dir(folder.path()).args(["--headless", "--keys", "keys"]).args(flags);
    program.arg("--apps").arg(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../apps"));
    for name in ["ANTHROPIC_API_KEY", "OPENAI_API_KEY", "GEMINI_API_KEY"] {
        program.env_remove(name);
    }
    for name in ["PROVIDER", "BRAIN_URL", "BRAIN_KEY", "MODEL", "EFFORT"] {
        program.env_remove(format!("SALMOS_{name}"));
    }
    for name in ["SALMOS_BOUNCER_MODEL", "SALMOS_BOUNCER_EFFORT"] {
        program.env_remove(name);
    }
    commands.iter().for_each(|command| {
        program.args(["--run", command]);
    });
    program.output().unwrap()
}

#[track_caller]
fn run(folder: &TempDir, commands: &[&str]) -> String {
    run_with(folder, &[], commands)
}

#[track_caller]
fn run_with(folder: &TempDir, flags: &[&str], commands: &[&str]) -> String {
    let output = salmos(folder, flags, commands);
    let text = String::from_utf8_lossy(&output.stdout).into_owned();
    assert!(output.status.success(), "{text}{}", String::from_utf8_lossy(&output.stderr));
    assert!(!text.contains(KEY), "the key was printed: {text}");
    text
}

/// Whether a file in this folder, or in one inside it, has the key in it.
fn files_with_key(folder: &Path) -> Vec<String> {
    let mut found = Vec::new();
    for entry in fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            found.extend(files_with_key(&path));
        } else if fs::read(&path).unwrap().windows(KEY.len()).any(|part| part == KEY.as_bytes()) {
            found.push(path.file_name().unwrap().to_string_lossy().into_owned());
        }
    }
    found
}

#[test]
fn a_person_connects_an_agent_in_the_settings_and_it_stays() {
    let folder = tempfile::tempdir().unwrap();
    let (address, requests) = provider("Hello from the fake model.");
    let server = address.trim_end_matches("/v1");
    let key = format!("submit settings os.secret:own@{server} {KEY}");
    let address = format!("submit settings field:address {address}");
    let text = run(
        &folder,
        &[
            "open settings",
            "pick settings tab 2",
            "assert The agent can change your apps",
            "pick settings provider 4",
            &address,
            &key,
            "assert Saved in keys",
            "submit settings field:large_model qwen",
            "assert Ready.",
            "ask notes say hello",
            "assert Hello from the fake model.",
            "events",
            "tree",
        ],
    );
    assert!(text.contains("os.secret"), "the event is there, without the key: {text}");

    let seen = std::mem::take(&mut *requests.lock().unwrap());
    let (check, question) = (&seen[0], seen.last().unwrap());
    assert!(check.0.starts_with("get /v1/models "), "{}", check.0);
    assert!(question.0.starts_with("post /v1/chat/completions "), "{}", question.0);
    assert!(question.0.contains(&format!("authorization: bearer {KEY}\r\n")));
    assert_eq!(question.1["model"], "qwen");
    assert!(!question.1.to_string().contains(KEY), "the model must not see the key");
    assert_eq!(files_with_key(folder.path()), ["keys"]);

    let text = run(&folder, &["open usage", "tree"]);
    assert!(text.contains(r#"0 Notes | 2 | 2 k | $0.00"#), "a model here costs nothing: {text}");

    // After a restart nobody has to enter anything.
    run(&folder, &["ask notes again", "assert Hello from the fake model."]);
    let seen = requests.lock().unwrap();
    assert_eq!(seen.len(), 2, "the start itself asks nothing");
    assert!(seen[0].0.contains(KEY));
}

#[test]
fn a_file_with_variables_is_all_that_somebody_needs() {
    let folder = tempfile::tempdir().unwrap();
    let (address, requests) = provider("Hello from the fake model.");
    let file = format!(
        "# My server\n  SALMOS_BRAIN_URL={address}  \nexport SALMOS_BRAIN_KEY='{KEY}'\n\
         SALMOS_MODEL=qwen\nSALMOS_EFFORT=high\nSALMOS_BOUNCER_MODEL=qwen-mini\n"
    );
    fs::write(folder.path().join("my.env"), file).unwrap();
    let flags = ["--env-file", "my.env"];
    let ask = ["ask notes say hello", "assert Hello from the fake model."];
    run_with(&folder, &flags, &ask);
    let seen = std::mem::take(&mut *requests.lock().unwrap());
    assert!(seen[0].0.contains(&format!("authorization: bearer {KEY}\r\n")));
    assert_eq!(
        (&seen[0].1["model"], &seen[0].1["reasoning_effort"]),
        (&json!("qwen"), &json!("high"))
    );

    // The answer of this server has no ideas in it, and the box says so.
    let commands = [
        "open notes",
        "click notes new",
        "open settings",
        "pick settings tab 2",
        "assert chosen with --brain or --env-file",
    ];
    run_with(&folder, &flags, &commands);
    assert!(requests.lock().unwrap().is_empty(), "nobody asked the model for anything");
    let text = run_with(&folder, &flags, &["open notes", "key ctrl+shift+space", "wait", "ascii"]);
    assert!(text.contains("the answer of the model"), "{text}");
    let seen = requests.lock().unwrap();
    assert_eq!((seen.len(), &seen[0].1["model"]), (1, &json!("qwen")));
}

#[test]
fn a_bad_file_with_variables_is_explained_without_its_values() {
    let folder = tempfile::tempdir().unwrap();
    fs::write(folder.path().join("bad.env"), format!("SALMOS_MODEL=qwen\n{KEY}\n")).unwrap();
    for (file, reason) in [("bad.env", "line 2"), ("none.env", "none.env")] {
        let output = salmos(&folder, &["--env-file", file], &["tree"]);
        let problem = String::from_utf8_lossy(&output.stderr);
        assert!(!output.status.success() && problem.contains(reason), "{problem}");
        assert!(!problem.contains(KEY), "{problem}");
    }
}

#[test]
fn an_unknown_file_with_keys_does_not_stop_the_start() {
    let folder = tempfile::tempdir().unwrap();
    fs::write(folder.path().join("keys"), format!("{{ \"keys\": \"{KEY}")).unwrap();
    let output = salmos(&folder, &[], &["open settings"]);
    let problem = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success() && problem.contains("damaged"), "{problem}");
    assert!(!problem.contains(KEY));
}

#[test]
fn the_keys_are_never_in_the_workspace() {
    let folder = tempfile::tempdir().unwrap();
    let mut program = Command::new(env!("CARGO_BIN_EXE_salmos"));
    program.current_dir(folder.path()).args(["--headless", "--keys", "workspace/keys"]);
    let output = program.args(["--run", "tree"]).output().unwrap();
    let problem = String::from_utf8_lossy(&output.stderr);
    assert!(!output.status.success() && problem.contains("--keys"), "{problem}");
}
