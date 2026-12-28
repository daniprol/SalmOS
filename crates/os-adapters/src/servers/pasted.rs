//! Understands what people copy from the page of a server: an address, a command, the JSON for a file such as
//! `mcp.json`, or a line for another program such as `claude mcp add`.

use os_core::{OsError, tr, tr_with};
use serde_json::{Map, Value as Json};

use super::command_line::{RUNNERS, read_command};
use super::saved::{Server, Value, Way};
use super::secret_parts::{address, argument, is_hidden_name, variable, whole};
use crate::http::is_near;

/// The keys under which programs keep their servers.
const LISTS: [&str; 5] = ["mcpServers", "servers", "mcp_servers", "context_servers", "mcp"];

/// All servers in a text. They have no id yet, and their secrets are still in them.
pub fn read(text: &str) -> Result<Vec<Server>, OsError> {
    let text = text.trim();
    let servers = if text.is_empty() {
        Vec::new()
    } else if is_address(text) {
        vec![at_address(None, text, &Map::new(), None)?]
    } else if text.starts_with(['{', '"']) {
        from_json(text)?
    } else {
        vec![read_command(text)?]
    };
    if servers.is_empty() {
        return Err(wrong(tr("there is no server in it")));
    }
    Ok(servers)
}

pub fn wrong(why: &str) -> OsError {
    OsError::Invalid(tr_with(
        "SalmOS can't read this: {why}. Paste the address, the command or the JSON from the page of the server",
        &[("why", &why)],
    ))
}

pub fn is_address(text: &str) -> bool {
    let is_url = text.starts_with("https://") || text.starts_with("http://");
    is_url && !text.contains(char::is_whitespace)
}

fn from_json(text: &str) -> Result<Vec<Server>, OsError> {
    let mut all = parse(text)?;
    for _ in 0..2 {
        // Some files have the list one step further in.
        let Some(list) = LISTS.iter().find_map(|name| all.get(*name)?.as_object().cloned()) else {
            break;
        };
        all = list;
    }
    if is_server(&all) {
        return Ok(vec![from_fields(None, &all)?]);
    }
    let servers = all.iter().filter_map(|(name, fields)| {
        let fields = fields.as_object().filter(|fields| is_server(fields))?;
        Some(from_fields(Some(name), fields))
    });
    servers.collect()
}

/// Pages often show only a part of a file, with comments or a comma too many.
fn parse(text: &str) -> Result<Map<String, Json>, OsError> {
    let clean = without_extras(text);
    let wrapped = format!("{{{}}}", clean.trim().trim_end_matches(','));
    let result = serde_json::from_str(&clean).or_else(|error| {
        // The error about the text as it is helps more than one about our own brackets.
        serde_json::from_str(&wrapped).map_err(|_| error)
    });
    // The message of the reader has the place, and no part of the text.
    result.map_err(|error| wrong(&error.to_string()))
}

/// The text without comments and without commas before a closing bracket.
fn without_extras(text: &str) -> String {
    let mut clean = String::new();
    let mut letters = text.chars().peekable();
    let (mut is_quoted, mut is_escaped) = (false, false);
    while let Some(letter) = letters.next() {
        if is_quoted {
            clean.push(letter);
            is_quoted = is_escaped || letter != '"';
            is_escaped = !is_escaped && letter == '\\';
        } else if letter == '/' && letters.peek() == Some(&'/') {
            // A line that was pasted into a field has lost its end, so nothing after it can be read.
            letters.by_ref().find(|it| *it == '\n');
        } else {
            is_quoted = letter == '"';
            if matches!(letter, '}' | ']') {
                let end = clean.trim_end().len();
                if clean[..end].ends_with(',') {
                    clean.truncate(end - 1);
                }
            }
            clean.push(letter);
        }
    }
    clean
}

fn is_server(fields: &Map<String, Json>) -> bool {
    fields.get("command").is_some_and(|it| it.is_string() || it.is_array())
        || address_in(fields).is_some()
}

fn address_in(fields: &Map<String, Json>) -> Option<&str> {
    ["url", "serverUrl", "httpUrl"].iter().find_map(|name| fields.get(*name)?.as_str())
}

fn from_fields(name: Option<&str>, fields: &Map<String, Json>) -> Result<Server, OsError> {
    if let Some(url) = address_in(fields) {
        let headers = fields.get("headers").and_then(Json::as_object).cloned().unwrap_or_default();
        let oauth = fields.get("oauth").or_else(|| fields.get("auth"));
        let client = oauth.and_then(|it| it.get("clientId").or_else(|| it.get("client_id")));
        return at_address(name, url, &headers, client.and_then(Json::as_str));
    }
    let list = |name: &str| -> Vec<String> {
        let items = fields.get(name).and_then(Json::as_array).into_iter().flatten();
        items.map(text_of).collect()
    };
    let mut words = match fields.get("command") {
        Some(Json::String(command)) => vec![command.clone()],
        _ => list("command"),
    };
    words.extend(list("args"));
    let variables = fields.get("env").or_else(|| fields.get("environment"));
    let variables = variables.and_then(Json::as_object).into_iter().flatten();
    let variables = variables.map(|(name, value)| (name.clone(), text_of(value))).collect();
    program(name, words, variables)
}

fn text_of(value: &Json) -> String {
    value.as_str().map_or_else(|| value.to_string(), String::from)
}

pub fn at_address(
    name: Option<&str>,
    url: &str,
    headers: &Map<String, Json>,
    client: Option<&str>,
) -> Result<Server, OsError> {
    let url = url.trim();
    if !is_address(url) {
        return Err(wrong(tr("its address doesn't begin with https://")));
    }
    // What goes there can be read by everybody on the way.
    if url.starts_with("http://") && !is_near(url) {
        return Err(wrong(tr("its address needs https://, because others could read along")));
    }
    let headers = headers.iter().map(|(name, value)| (name.clone(), whole(name, &text_of(value))));
    let way = Way::Address {
        url: address(url),
        headers: headers.collect(),
        client: client.map(Value::plain),
    };
    Ok(new(name.map_or_else(|| name_of_address(url), String::from), way))
}

/// A program with its arguments, as separate words.
pub fn program(
    name: Option<&str>,
    words: Vec<String>,
    variables: Vec<(String, String)>,
) -> Result<Server, OsError> {
    let mut words = words.into_iter();
    let command = words.next().filter(|word| !word.trim().is_empty());
    let command = command.ok_or_else(|| wrong(tr("there is no program in it")))?;
    let words: Vec<String> = words.collect();
    let name = name.map_or_else(|| name_of_program(&command, &words), String::from);
    let mut arguments: Vec<Value> = Vec::new();
    for (index, word) in words.iter().enumerate() {
        // `--api-key` says what comes next.
        let before = index.checked_sub(1).and_then(|index| words.get(index));
        let label = before.filter(|it| it.starts_with('-') && !it.contains('='));
        arguments.push(match label {
            Some(flag) if is_hidden_name(flag) && !word.starts_with('-') => whole(flag, word),
            flag => argument(flag.map_or("", String::as_str), word),
        });
    }
    let variables = variables.into_iter().map(|(name, value)| {
        let value = variable(&name, &value);
        (name, value)
    });
    Ok(new(name, Way::Program { command, arguments, variables: variables.collect() }))
}

fn new(name: String, way: Way) -> Server {
    Server { id: String::new(), name, way, may_start: false, signs_in: false, tools: None }
}

/// The name of a server that has none begins with a capital letter, like the names that people give.
pub fn capital(name: &str) -> String {
    let mut letters = name.chars();
    letters.next().map(|first| first.to_uppercase().chain(letters).collect()).unwrap_or_default()
}

/// `https://mcp.notion.com/mcp` is `Notion`.
fn name_of_address(url: &str) -> String {
    let url = url::Url::parse(url).ok();
    let host = url.as_ref().and_then(url::Url::host_str).unwrap_or("server");
    let parts: Vec<&str> = host.split('.').collect();
    let is_number = parts.last().is_some_and(|it| it.chars().all(|it| it.is_ascii_digit()));
    match parts.as_slice() {
        _ if is_number => "Local".into(),
        ["localhost"] | [] => "Local".into(),
        [one] => capital(one),
        [.., name, _] => capital(name),
    }
}

/// `npx -y @modelcontextprotocol/server-everything@1.0` is `Everything`.
fn name_of_program(command: &str, words: &[String]) -> String {
    let file = |path: &str| path.rsplit(['/', '\\']).next().unwrap_or(path).to_string();
    let program = file(command);
    let program = program.trim_end_matches(".exe").trim_end_matches(".cmd").to_string();
    let steps = ["run", "exec", "dlx", "x", "tool"];
    let is_name = |word: &&String| !word.starts_with('-') && !steps.contains(&word.as_str());
    // The image of Docker comes last, after flags with values of their own.
    let is_last = matches!(program.as_str(), "docker" | "podman");
    let mut named = words.iter().filter(is_name);
    let package = if is_last { named.next_back() } else { named.next() };
    let name = match package {
        Some(package) if RUNNERS.contains(&program.as_str()) => file(package),
        _ => program,
    };
    let name = name.split(['@', ':']).next().unwrap_or(&name);
    let name = name.trim_end_matches(".js").trim_end_matches(".py");
    let short = ["mcp-server-", "server-", "mcp-"].iter().find_map(|it| name.strip_prefix(it));
    let name = short.unwrap_or(name);
    let short = ["-mcp-server", "-mcp", "-server"].iter().find_map(|it| name.strip_suffix(it));
    capital(short.unwrap_or(name))
}
