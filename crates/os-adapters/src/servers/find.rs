//! Looks for servers in the public list of those who make the protocol, <https://registry.modelcontextprotocol.io>.
//!
//! Anybody can publish there. The list checks only that a publisher owns the name before the `/`, so that name is
//! what a person needs to see, and nothing from here is started or reached before they say so.

use std::time::Duration;

use os_core::{FoundServer, OsError, tr, tr_with};
use serde_json::{Map, Value, json};

use super::pasted::{self, capital};
use crate::http::{client, no_answer};

const LIST: &str = "https://registry.modelcontextprotocol.io/v0.1/servers";
const TIMEOUT: Duration = Duration::from_secs(20);
/// The list has no order that helps, so more are read than shown.
const READ: usize = 100;
const SHOWN: usize = 20;
const MAX_ABOUT: usize = 200;

pub fn find(word: &str) -> Result<Vec<FoundServer>, OsError> {
    find_at(LIST, word)
}

pub fn find_at(list: &str, word: &str) -> Result<Vec<FoundServer>, OsError> {
    let word = word.trim();
    if word.is_empty() {
        return Ok(Vec::new());
    }
    let request = client(list).get(list).config().timeout_global(Some(TIMEOUT)).build();
    let request = request.query("search", word).query("version", "latest");
    let answer = request.query("limit", READ.to_string()).call();
    let failed = |error: ureq::Error| OsError::Web(no_answer(list, &error));
    let mut answer = answer.map_err(failed)?;
    if !answer.status().is_success() {
        let status = answer.status().as_u16();
        return Err(OsError::Web(tr_with(
            "the public list of servers doesn't work now (HTTP {status})",
            &[("status", &status)],
        )));
    }
    let answer: Value = answer.body_mut().read_json().map_err(failed)?;
    let servers = answer["servers"].as_array().ok_or_else(|| {
        OsError::Web(tr("the public list of servers gave no proper answer").into())
    })?;
    let is_active = |entry: &&Value| {
        let official = &entry["_meta"]["io.modelcontextprotocol.registry/official"];
        official["status"].as_str().is_none_or(|status| status == "active")
    };
    let mut found: Vec<FoundServer> =
        servers.iter().filter(is_active).filter_map(|entry| read(&entry["server"])).collect();
    let word = word.to_lowercase();
    // Stable, so the order of the list stays within each group.
    found.sort_by_key(|server| rank(server, &word));
    found.truncate(SHOWN);
    Ok(found)
}

/// The server of the maker of a thing comes before those of others about the same thing.
fn rank(server: &FoundServer, word: &str) -> usize {
    let publisher = server.publisher.to_lowercase();
    let is_maker = match publisher.strip_prefix("github.com/") {
        // Everybody can have an account with a name that is still free, so that counts less.
        Some(account) => return if account == word { 1 } else { 3 },
        None => publisher.split('.').any(|part| part == word),
    };
    if is_maker {
        0
    } else if server.name.to_lowercase() == word {
        2
    } else {
        3
    }
}

fn read(server: &Value) -> Option<FoundServer> {
    let id = server["name"].as_str()?;
    let (space, short) = id.split_once('/')?;
    let config = remote(server).or_else(|| package(server))?;
    let name = readable(server["title"].as_str().unwrap_or(short));
    let config = json!({ "mcpServers": { (name.as_str()): config } }).to_string();
    // What SalmOS can't read here, it can't add either.
    let read = pasted::read(&config).ok()?.pop()?;
    let about = server["description"].as_str().unwrap_or_default();
    Some(FoundServer {
        name: name.chars().take(60).collect(),
        about: about.chars().take(MAX_ABOUT).collect(),
        publisher: publisher(space),
        place: read.place(),
        is_program: matches!(read.way, super::saved::Way::Program { .. }),
        config,
    })
}

/// `mcp-weather` is `Mcp weather`. A name with spaces was written for people already.
fn readable(name: &str) -> String {
    if name.contains(' ') { name.into() } else { capital(&name.replace(['-', '_'], " ")) }
}

/// `com.notion` is `notion.com`, and `io.github.ana` is `github.com/ana`.
fn publisher(space: &str) -> String {
    if let Some(account) = space.strip_prefix("io.github.") {
        return format!("github.com/{account}");
    }
    space.rsplit('.').collect::<Vec<_>>().join(".")
}

/// A server at an address needs nothing on this computer, so it comes first.
fn remote(server: &Value) -> Option<Value> {
    let remotes = server["remotes"].as_array()?;
    let remote = remotes.iter().find(|remote| remote["type"] == "streamable-http")?;
    let headers = remote["headers"].as_array().into_iter().flatten().filter_map(needed);
    Some(json!({ "url": remote["url"], "headers": headers.collect::<Map<_, _>>() }))
}

fn package(server: &Value) -> Option<Value> {
    let packages = server["packages"].as_array()?.iter();
    packages.filter(|it| it["transport"]["type"] == "stdio").find_map(|package| {
        let (id, version) = (package["identifier"].as_str()?, package["version"].as_str());
        let with = |sign: &str| {
            version.map_or_else(|| id.to_string(), |version| format!("{id}{sign}{version}"))
        };
        let variables: Map<_, _> =
            list(&package["environmentVariables"]).filter_map(needed).collect();
        let before = list(&package["runtimeArguments"]).flat_map(argument);
        let after = list(&package["packageArguments"]).flat_map(argument);
        let (command, first, name) = match package["registryType"].as_str()? {
            "npm" => ("npx", vec!["-y".to_string()], with("@")),
            "pypi" => ("uvx", Vec::new(), with("@")),
            "oci" => {
                // The container has no variables of this computer but those that are named.
                let named = variables.keys().flat_map(|name| ["-e".to_string(), name.clone()]);
                let words = ["run", "-i", "--rm"].map(String::from).into_iter().chain(named);
                ("docker", words.collect(), id.to_string())
            }
            _ => return None,
        };
        let words: Vec<String> =
            first.into_iter().chain(before).chain([name]).chain(after).collect();
        Some(json!({ "command": command, "args": words, "env": variables }))
    })
}

fn list(value: &Value) -> impl Iterator<Item = &Value> {
    value.as_array().into_iter().flatten()
}

/// The name and value of a header or variable. Those that nobody must fill in are left out.
fn needed(field: &Value) -> Option<(String, Value)> {
    let name = field["name"].as_str()?;
    Some((name.into(), value_of(field, name)?.into()))
}

/// What is fixed or usual, or a gap that the person fills in.
fn value_of(field: &Value, name: &str) -> Option<String> {
    let known = field["value"].as_str().or_else(|| field["default"].as_str());
    let is_needed = field["isRequired"] == true;
    known.map(String::from).or_else(|| is_needed.then(|| format!("${{{name}}}")))
}

fn argument(field: &Value) -> Vec<String> {
    if field["type"] == "named" {
        let Some(name) = field["name"].as_str() else { return Vec::new() };
        let value = value_of(field, name.trim_start_matches('-'));
        return value.map_or_else(Vec::new, |value| vec![name.into(), value]);
    }
    let name = field["valueHint"].as_str().or_else(|| field["name"].as_str()).unwrap_or("value");
    value_of(field, name).into_iter().collect()
}
