//! Reads a command as people paste it: for a program, or for another program that adds servers.

use os_core::{OsError, tr};
use serde_json::{Map, Value as Json};

use super::pasted::{at_address, is_address, program, wrong};
use super::saved::Server;

/// Programs that start another one, which has the better name.
pub const RUNNERS: [&str; 13] = [
    "npx", "uvx", "bunx", "pnpm", "yarn", "docker", "podman", "node", "python", "python3", "uv",
    "bun", "deno",
];
/// Whether the program is one of these, also as `/usr/bin/node` or `npx.cmd`.
pub fn is_runner(program: &str) -> bool {
    let file = program.rsplit(['/', '\\']).next().unwrap_or(program);
    let name = file.split_once('.').map_or(file, |(name, _)| name);
    RUNNERS.contains(&name.to_lowercase().as_str())
}

/// What only a shell understands. SalmOS starts one program and no shell.
const SHELL: [&str; 9] = ["|", "||", "&", "&&", ";", ">", ">>", "<", "2>"];

pub fn read_command(text: &str) -> Result<Server, OsError> {
    let mut words = split(text)?;
    if words.first().is_some_and(|word| word == "$" || word == "%") {
        words.remove(0);
    }
    if words.iter().any(|word| SHELL.contains(&word.as_str())) {
        return Err(wrong(tr("it is more than one command")));
    }
    // `claude mcp add` and its relatives.
    if let [_, mcp, add, rest @ ..] = words.as_slice()
        && mcp == "mcp"
        && add == "add"
    {
        return read_add(rest);
    }
    let is_variable = |word: &String| {
        word.split_once('=').is_some_and(|(name, _)| {
            !name.is_empty() && name.chars().all(|it| it.is_ascii_alphanumeric() || it == '_')
        })
    };
    let count = words.iter().take_while(|word| is_variable(word)).count();
    let program_words = words.split_off(count);
    let variables = words.iter().filter_map(|word| pair(word, '=')).collect();
    program(None, program_words, variables)
}

/// The words after `mcp add`: `[flags] <name> <address>` or `[flags] <name> -- <program> <arguments>`.
pub fn read_add(words: &[String]) -> Result<Server, OsError> {
    let (mut variables, mut headers) = (Vec::new(), Map::new());
    let (mut client, mut plain) = (None, Vec::new());
    let mut words = words.iter();
    while let Some(word) = words.next() {
        let (flag, value) = match word.split_once('=') {
            Some((flag, value)) if flag.starts_with("--") => (flag, Some(value.to_string())),
            _ => (word.as_str(), None),
        };
        let mut value = || value.clone().or_else(|| words.next().cloned()).unwrap_or_default();
        match flag {
            "--" => {
                plain.extend(words.cloned());
                break;
            }
            // Once the program is named, all else belongs to it.
            _ if plain.len() > 1 || !flag.starts_with('-') => plain.push(word.clone()),
            "-e" | "--env" => variables.extend(pair(&value(), '=')),
            "-H" | "--header" => {
                let header = pair(&value(), ':');
                headers.extend(header.map(|(name, value)| (name, Json::String(value))));
            }
            "--client-id" => client = Some(value()),
            // How it is reached is known from its address, and the rest is about the other program.
            "-t" | "--transport" | "-s" | "--scope" | "--callback-port" => drop(value()),
            "--url" => plain.push(value()),
            _ => {}
        }
    }
    let [name, rest @ ..] = plain.as_slice() else {
        return Err(wrong(tr("there is no program in it")));
    };
    // Some people leave the name out.
    if RUNNERS.contains(&name.as_str()) && !rest.is_empty() {
        return program(None, plain, variables);
    }
    match rest {
        // Without a name.
        [] if is_address(name) => at_address(None, name, &headers, client.as_deref()),
        [address] if is_address(address) => {
            at_address(Some(name), address, &headers, client.as_deref())
        }
        _ => program(Some(name), rest.to_vec(), variables),
    }
}

/// `NAME=value` or `Name: value`.
fn pair(text: &str, between: char) -> Option<(String, String)> {
    let (name, value) = text.split_once(between)?;
    Some((name.trim().into(), value.trim().into()))
}

/// The words of a command, with quotes as in a shell. A backslash only counts before a quote, a space or the end
/// of a line, because Windows has it in paths.
fn split(text: &str) -> Result<Vec<String>, OsError> {
    let mut words = Vec::new();
    let mut word: Option<String> = None;
    let mut quote = None;
    let mut letters = text.chars().peekable();
    while let Some(letter) = letters.next() {
        match (quote, letter) {
            (Some(open), _) if letter == open => quote = None,
            (Some('\''), _) => word.get_or_insert_default().push(letter),
            (_, '\\') if letters.peek().is_some_and(|it| matches!(it, '"' | '\'' | ' ' | '\n')) => {
                let next = letters.next().filter(|it| *it != '\n');
                if let Some(next) = next {
                    word.get_or_insert_default().push(next);
                }
            }
            (None, '"' | '\'') => {
                quote = Some(letter);
                word.get_or_insert_default();
            }
            (None, _) if letter.is_whitespace() => words.extend(word.take()),
            _ => word.get_or_insert_default().push(letter),
        }
    }
    if quote.is_some() {
        return Err(wrong(tr("a quote in it has no end")));
    }
    words.extend(word);
    Ok(words)
}
