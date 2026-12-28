//! Servers that are programs on this computer. The program of these tests plays the server itself.

use std::io::{BufRead, Write, stdin, stdout};

use super::*;

/// The variable that makes a server of [`the_server`].
const PLAY: &str = "SMALL_SERVER";

fn config(fields: Value) -> String {
    let own_name = "servers::tests::programs::the_server";
    let mut server = json!({
        "command": std::env::current_exe().unwrap(),
        // With one thread, the names of the tests would be in the way of the messages.
        "args": [own_name, "--exact", "--nocapture", "--test-threads=2"],
        "env": { PLAY: "on" },
    });
    for (name, value) in fields.as_object().unwrap() {
        server["env"][name] = value.clone();
    }
    json!({ "mcpServers": { "small": server } }).to_string()
}

/// Not a test, but the server: it reads messages from its input, one in each line, and writes its answers.
#[test]
fn the_server() {
    if std::env::var(PLAY).is_err() {
        return;
    }
    if std::env::var("BROKEN").is_ok() {
        eprintln!("I need a key\nand a better day");
        std::process::exit(1);
    }
    for line in stdin().lock().lines() {
        let message = serde_json::from_str(&line.unwrap()).unwrap();
        if let Some(answer) = answers::answer(&message) {
            let mut out = stdout().lock();
            writeln!(out, "{answer}").unwrap();
            out.flush().unwrap();
        }
    }
    std::process::exit(0);
}

#[test]
fn a_program_starts_only_after_a_yes_and_gets_few_variables() {
    let desk = desk();
    desk.add(&config(json!({ "SMALL_KEY": "secret-1" }))).unwrap();
    let before = desk.server("small");
    let added = before.added().unwrap();
    assert!(added.is_program && !added.may_start && !added.lacks_value());
    assert!(added.place.contains("SMALL_KEY=••• "), "{}", added.place);
    // Not even with a tool that somebody makes up.
    let say = ServiceTool { id: "small.say".into(), ..ServiceTool::default() };
    let error = (desk.services.call)(&before, &say, &json!({})).unwrap_err().to_string();
    assert!(error.contains("has not started this program yet"), "{error}");

    assert_eq!(desk.connect("small"), Ok(()));
    assert!(desk.added("small").is_ready());
    let variable = |name: &str| desk.call("small.variable", json!({ "name": name })).unwrap();
    // What the program was given is a secret, also in its own answers.
    assert_eq!(variable("SMALL_KEY"), "(hidden)");
    assert_ne!(variable("PATH"), "not there");
    // Cargo sets this one for the tests, and it stands for all that is of no use to a server.
    assert!(std::env::var("CARGO_MANIFEST_DIR").is_ok());
    assert_eq!(variable("CARGO_MANIFEST_DIR"), "not there");
    let folder = desk.call("small.folder", json!({})).unwrap();
    assert!(!Path::new(folder.as_str().unwrap()).starts_with(desk.path()), "{folder}");
}

#[test]
fn a_program_that_ends_says_why_and_starts_again() {
    let desk = desk();
    desk.add(&config(json!({ "BROKEN": "yes" }))).unwrap();
    let error = desk.connect("small").unwrap_err();
    assert!(error.contains("It said: I need a key\nand a better day"), "{error}");

    desk.add(&config(json!({}))).unwrap();
    assert_eq!(desk.connect("small_2"), Ok(()));
    let error = desk.call("small_2.end", json!({})).unwrap_err();
    assert!(error.contains("Look at small whether it worked"), "{error}");
    assert_eq!(desk.call("small_2.say", json!({ "text": "hi" })), Ok(json!("hi to you")));
}

#[test]
fn a_file_that_agents_can_change_is_not_started() {
    let desk = desk();
    let file = desk.path().join("workspace/server.js");
    std::fs::write(&file, "").unwrap();
    for command in [json!(["node", file]), json!([file])] {
        let ids = desk.add(&json!({ "command": command }).to_string()).unwrap();
        let error = desk.connect(&ids[0]).unwrap_err();
        assert!(error.contains("is in the SalmOS folder"), "{error}");
    }
    let folder = desk.path().join("workspace");
    let search = json!({ "NODE_PATH": folder });
    for config in [
        json!({ "command": "node", "args": [folder] }),
        json!({ "command": "uv", "args": ["--directory", folder, "run", "server"] }),
        json!({ "command": "uvx", "args": [format!("--from={}", folder.display()), "server"] }),
        json!({ "command": "npx", "args": ["-y", "@acme/server"], "env": search }),
    ] {
        let ids = desk.add(&config.to_string()).unwrap();
        let error = desk.connect(&ids[0]).unwrap_err();
        assert!(error.contains("is in the SalmOS folder"), "{config}: {error}");
    }
    // As something that the server is about, the folder is fine.
    let ids = desk.add(&config(json!({ "ABOUT": desk.path().join("workspace") }))).unwrap();
    assert_eq!(desk.connect(&ids[0]), Ok(()));
}

#[test]
fn a_program_that_is_not_there_is_named() {
    let desk = desk();
    desk.add("no-such-program-here --fast").unwrap();
    let error = desk.connect("no_such_program_here").unwrap_err();
    assert!(error.contains("`no-such-program-here` was not found"), "{error}");
}
