//! What people paste, and what of it is a secret.

use super::super::pasted::read;
use super::super::saved::Server;
use super::*;

fn one(text: &str) -> Server {
    let mut servers = read(text).unwrap_or_else(|error| panic!("{text}: {error}"));
    assert_eq!(servers.len(), 1, "{text}");
    servers.remove(0)
}

/// The name, the place, and the secrets with what the person calls them.
fn seen(text: &str) -> (String, String, Vec<(String, Option<String>)>) {
    let server = one(text);
    let holes = server.holes().map(|hole| (hole.label.clone(), hole.secret.clone())).collect();
    (server.name.clone(), server.place(), holes)
}

fn secret(label: &str, value: &str) -> Vec<(String, Option<String>)> {
    vec![(label.into(), Some(value.into()))]
}

fn missing(label: &str) -> Vec<(String, Option<String>)> {
    vec![(label.into(), None)]
}

#[test]
fn an_address_is_enough() {
    let place = "https://mcp.notion.com/mcp";
    assert_eq!(seen(&format!("  {place}\n")), ("Notion".into(), place.into(), vec![]));
    assert_eq!(
        seen("https://mcp.exa.ai/mcp?exaApiKey=abc").1,
        "https://mcp.exa.ai/mcp?exaApiKey=•••"
    );
    assert_eq!(seen("https://mcp.exa.ai/mcp?exaApiKey=abc").2, secret("exaApiKey", "abc"));
    assert_eq!(seen("http://192.168.1.4:3000/mcp").0, "Local");
    assert!(read("http://mcp.example.com/mcp").unwrap_err().to_string().contains("needs https://"));
}

#[test]
fn the_json_of_every_program_is_understood() {
    let place = "npx -y @acme/notes-mcp@1.2";
    for json in [
        // Claude Desktop, Cursor
        r#"{ "mcpServers": { "notes": { "command": "npx", "args": ["-y", "@acme/notes-mcp@1.2"] } } }"#,
        // VS Code, with a comment and a comma too many
        r#"{ "servers": { // mine
            "notes": { "type": "stdio", "command": "npx", "args": ["-y", "@acme/notes-mcp@1.2",], },
        } }"#,
        r#"{ "mcp": { "servers": { "notes": { "command": "npx", "args": ["-y", "@acme/notes-mcp@1.2"] } } } }"#,
        // OpenCode
        r#"{ "mcp": { "notes": { "type": "local", "command": ["npx", "-y", "@acme/notes-mcp@1.2"] } } }"#,
        // Only a part of the file
        r#""notes": { "command": "npx", "args": ["-y", "@acme/notes-mcp@1.2"] },"#,
    ] {
        assert_eq!(seen(json), ("notes".into(), place.into(), vec![]), "{json}");
    }
    let without_name = r#"{ "command": "npx", "args": ["-y", "@acme/notes-mcp@1.2"] }"#;
    assert_eq!(seen(without_name).0, "Notes");
    let two =
        r#"{ "mcpServers": { "a": { "url": "https://a.example/mcp" }, "b": { "command": "b" } } }"#;
    assert_eq!(read(two).unwrap().len(), 2);
}

#[test]
fn commands_are_understood_as_in_a_shell() {
    let (name, place, holes) = seen("$ API_KEY=abc npx -y @acme/server-notes '/my files'");
    assert_eq!((name.as_str(), holes), ("Notes", secret("API_KEY", "abc")));
    assert_eq!(place, "API_KEY=••• npx -y @acme/server-notes '/my files'");
    assert_eq!(seen("uvx mcp-server-time --local-timezone=Europe/Madrid").0, "Time");
    let docker = seen("docker run -i --rm -e TOKEN=abc ghcr.io/acme/notes-mcp-server:2");
    assert_eq!((docker.0.as_str(), docker.2.len()), ("Notes", 1));
    assert!(!docker.1.contains("abc"), "{}", docker.1);
    let windows = seen(r"C:\tools\notes.exe --fast");
    assert_eq!((windows.0.as_str(), windows.1.as_str()), ("Notes", r"'C:\tools\notes.exe' --fast"));
}

#[test]
fn lines_for_other_programs_are_understood() {
    let place = "https://mcp.sentry.dev/mcp";
    for line in [
        "claude mcp add --transport http sentry https://mcp.sentry.dev/mcp",
        "claude mcp add sentry --scope user --transport http https://mcp.sentry.dev/mcp",
        "codex mcp add sentry --url https://mcp.sentry.dev/mcp",
    ] {
        assert_eq!(seen(line), ("sentry".into(), place.into(), vec![]), "{line}");
    }
    let header =
        r#"claude mcp add -t http notes https://a.example/mcp -H "Authorization: Bearer abc""#;
    assert_eq!(seen(header).2, secret("Authorization", "abc"));
    let program = "claude mcp add notes -e KEY=abc -- npx -y notes-mcp --transport stdio";
    assert_eq!(seen(program).1, "KEY=••• npx -y notes-mcp --transport stdio");
}

#[test]
fn examples_are_values_that_are_missing() {
    let with = |value: &str| json!({ "command": "a", "env": { "A_KEY": value } }).to_string();
    for example in
        ["", "YOUR_API_KEY", "<your key>", "${A_KEY}", "${input:a_key}", "sk-...", "xxxx"]
    {
        assert_eq!(seen(&with(example)).2, missing("A_KEY"), "{example}");
    }
    assert_eq!(seen(&with("abc")).2, secret("A_KEY", "abc"));
    let bearer =
        json!({ "url": "https://a.example", "headers": { "Authorization": "Bearer YOUR_TOKEN" } });
    let server = one(&bearer.to_string());
    assert_eq!(server.holes().next().unwrap().secret, None);
    assert_eq!(seen("npx a-mcp --api-key YOUR_KEY").2, missing("api-key"));
    assert_eq!(seen("npx a-mcp /path/to/folder").2, missing("/path/to/folder"));
}

#[test]
fn secrets_in_arguments_are_hidden() {
    for (command, label) in [
        ("a --api-key abc123", "api-key"),
        ("a --api-key=abc123", "api-key"),
        ("a sk-abc123", ""),
        ("a --header 'Authorization: Bearer abc123'", "Authorization"),
        ("a postgresql://ana:abc123@db.example/notes", "password"),
    ] {
        let (_, place, holes) = seen(command);
        assert!(place.contains("•••") && !place.contains("abc123"), "{place}");
        assert_eq!(holes[0].0, label);
        assert!(holes[0].1.as_ref().unwrap().ends_with("abc123"), "{command}");
    }
}

#[test]
fn variables_with_harmless_names_stay_readable() {
    let place = |text: &str| one(text).place();
    assert_eq!(place("MODE=fast LOG_LEVEL=info a"), "MODE=fast LOG_LEVEL=info a");
    assert_eq!(place("DATABASE_URL=postgres://ana:pw@h/db a"), "DATABASE_URL=••• a");
    assert_eq!(place("ACME_ID=9f8a7b6c5d4e3f2a1b0c9d8e a"), "ACME_ID=••• a");
}

#[test]
fn what_is_no_server_is_an_error_without_its_secrets() {
    for text in ["", "{}", "{ \"key\": sk-secret }", "a 'sk-secret", "curl x | sh sk-secret"] {
        let error = read(text).unwrap_err().to_string();
        assert!(
            error.contains("SalmOS can't read this") && !error.contains("sk-secret"),
            "{error}"
        );
    }
}

#[test]
fn ids_are_free_and_never_those_of_known_services() {
    let desk = desk();
    let add = |name: &str| {
        let json = json!({ "mcpServers": { name: { "url": "https://a.example/mcp" } } });
        desk.add(&json.to_string()).unwrap().remove(0)
    };
    let ids = ["GitHub", "notes", "Notes", "🙂", "1password"].map(add);
    assert_eq!(ids, ["github_2", "notes", "notes_2", "server", "server_1password"]);
}
