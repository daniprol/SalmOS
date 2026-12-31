//! `salmos mcp`: the connections of the agent and of apps, for people who are in a terminal. It takes the same words as
//! `claude mcp` and its relatives, because most pages show those.
//!
//! Nothing is reached or started here. The person does that in the App drawer, where they see what they agree to. `serve` is the
//! other direction: the program that an agent outside of SalmOS starts to get to its windows, see [`os_adapters::door`].

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;

use clap::Subcommand;
use os_adapters::secrets::Keys;
use os_adapters::{door, services};
use os_core::{Door, OsError, Secrets, Servers, Service, SignIn};
use os_engine::harness::prompt;
use os_engine::services::catalog;

use crate::brains;
use crate::options::Options;

/// The guide is written for the agent inside, which has more tools.
const FOR_OTHERS: &str = "You work from outside of SalmOS. You have only the tools of this server and the windows that the person gave you, \
                          so skip what is about other tools, files, commands or helpers here.\n\n";
const WHERE: &str = "open SalmOS, App drawer, Connections";

#[derive(Debug, Clone, PartialEq, Subcommand)]
pub enum McpJob {
    /// Add one: its address, its command, or the JSON that its website shows
    #[command(after_help = "Examples:
  salmos mcp add https://mcp.linear.app/mcp
  salmos mcp add linear https://mcp.linear.app/mcp --header 'Authorization: Bearer <key>'
  salmos mcp add files -- npx -y @modelcontextprotocol/server-filesystem ~/notes
  salmos mcp add '{ \"mcpServers\": { … } }'")]
    Add {
        /// [flags] [name] <address>, or [flags] [name] -- <program> <arguments>. The flags are --header and --env
        #[arg(required = true, trailing_var_arg = true, allow_hyphen_values = true)]
        words: Vec<String>,
    },

    /// Show which ones there are, and what they need
    List,

    /// Forget one, with its keys
    Remove {
        /// As `salmos mcp list` shows it
        name: String,
    },

    /// For the settings of another agent, such as Claude Code: lets it use the windows of the SalmOS that is open. You
    /// switch it on in Settings, on the page Agent, which also shows the command for the other agent
    Serve {
        /// The memory of that SalmOS, when it is not the usual one
        #[arg(long, value_name = "FILE")]
        data: Option<PathBuf>,
    },
}

/// The way in for agents outside of the SalmOS that starts with these options.
pub fn door(options: &Options) -> Option<Door> {
    let program = std::env::current_exe().ok()?;
    let data = std::path::absolute(&options.data).ok()?;
    let serve = format!("{} mcp serve --data {}", quoted(&program), quoted(&data));
    let guide = format!("{FOR_OTHERS}{}", prompt::system_prompt());
    Some(door::door(door_file(&data), &serve, prompt::tool_schemas(), guide))
}

/// Where the open SalmOS says how to reach it.
fn door_file(data: &Path) -> PathBuf {
    data.with_extension("door.json")
}

/// For a command line, and only when it needs it.
fn quoted(path: &Path) -> String {
    let path = path.display().to_string();
    let is_plain = |it: char| it.is_alphanumeric() || "/\\:._-".contains(it);
    match path.chars().all(is_plain) {
        true => path,
        false if cfg!(windows) => format!("\"{path}\""),
        false => format!("'{}'", path.replace('\'', r"'\''")),
    }
}

pub fn run(job: &McpJob, keys: Option<PathBuf>, options: &Options) -> Result<ExitCode, OsError> {
    if let McpJob::Serve { data } = job {
        let data = data.as_ref().unwrap_or(&options.data);
        let ended = door::pass_on(&door_file(data), std::io::stdin(), std::io::stdout());
        // The other agent shows this or keeps it in its log.
        ended.as_ref().inspect_err(|problem| eprintln!("{problem}")).ok();
        return Ok(if ended.is_ok() { ExitCode::SUCCESS } else { ExitCode::FAILURE });
    }
    let keys =
        keys.map(|file| Arc::new(Keys::in_file(file))).unwrap_or_else(|| brains::keys(options));
    let services = services::connect(keys.clone(), options.workspace.clone());
    let servers = services.servers;
    let servers = servers.ok_or_else(|| OsError::Denied("this computer can't have any".into()))?;
    match job {
        McpJob::Add { words } => {
            for id in (servers.add)(&as_text(words))? {
                let added = (servers.list)()?.into_iter().find(|server| server.id == id);
                println!("{}", added.as_ref().map_or(String::new(), next_step));
            }
        }
        McpJob::List => print!("{}", list(&servers, &brains::secrets(&keys))?),
        McpJob::Remove { name } => {
            let server = (servers.list)()?.into_iter().find(|server| is_named(server, name));
            let server = server.ok_or_else(|| {
                OsError::Invalid(format!("there is no `{name}`. `salmos mcp list` shows all"))
            })?;
            (servers.remove)(&server.id)?;
            println!("Removed {}.", server.name);
        }
        McpJob::Serve { .. } => {}
    }
    Ok(ExitCode::SUCCESS)
}

/// What a person would paste. One word is that already, such as JSON or an address.
fn as_text(words: &[String]) -> String {
    match words {
        [text] => text.clone(),
        words => {
            let quoted = words.iter().map(|word| format!("'{}'", word.replace('\'', r"'\''")));
            format!("salmos mcp add {}", quoted.collect::<Vec<_>>().join(" "))
        }
    }
}

fn is_named(server: &Service, name: &str) -> bool {
    server.id == name || server.name.eq_ignore_ascii_case(name)
}

fn next_step(server: &Service) -> String {
    let Some(added) = server.added() else { return String::new() };
    let missing = added.values.iter().filter(|value| !value.is_there);
    let missing: Vec<&str> = missing.map(|value| value.label.as_str()).collect();
    let next = if !missing.is_empty() {
        format!("It needs {}: {WHERE}, and enter it there.", missing.join(", "))
    } else if added.is_program {
        format!("It starts only after your yes: {WHERE}. It would run: {}", added.place)
    } else {
        format!("To connect it, {WHERE}.")
    };
    format!("Added {}. {next}", server.name)
}

/// One line for each: its name, how it is, and how many tools it has.
fn list(servers: &Servers, secrets: &Secrets) -> Result<String, OsError> {
    let has_key = |service: &Service| secrets.names.contains(&service.key_name());
    let known = catalog().into_iter().filter(has_key);
    let all: Vec<Service> = known.chain((servers.list)()?).collect();
    if all.is_empty() {
        return Ok("There are none. `salmos mcp add <address>` adds one.\n".into());
    }
    let longest = all.iter().map(|service| service.name.chars().count()).max().unwrap_or(0);
    let line = |service: &Service| {
        let (state, tools) = (state(service), service.tools.len());
        let tools = if tools == 0 { String::new() } else { format!("{tools} tools") };
        let line = format!("{:longest$}  {state:<18}  {tools}", service.name);
        format!("{}\n", line.trim_end())
    };
    Ok(all.iter().map(line).collect())
}

fn state(service: &Service) -> &'static str {
    let SignIn::Added(added) = &service.sign_in else { return "connected" };
    if added.lacks_value() {
        "needs a value"
    } else if added.is_program && !added.may_start {
        "not started"
    } else if added.wants_sign_in {
        if added.was_reached { "sign in again" } else { "sign in" }
    } else if !added.was_reached {
        "not connected yet"
    } else {
        "connected"
    }
}

#[cfg(test)]
mod tests {
    use clap::Parser;

    use super::*;
    use crate::options::Job;

    fn words_of(line: &[&str]) -> Vec<String> {
        let options = Options::parse_from([&["salmos", "mcp", "add"], line].concat());
        match options.job {
            Some(Job::Mcp { job: McpJob::Add { words }, .. }) => words,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn everything_after_add_stays_as_it_is() {
        let line = ["-e", "KEY=a b", "files", "--", "npx", "-y", "it's", "--help"];
        assert_eq!(words_of(&line), line);
        assert_eq!(
            as_text(&words_of(&line)),
            r"salmos mcp add '-e' 'KEY=a b' 'files' '--' 'npx' '-y' 'it'\''s' '--help'"
        );
        assert_eq!(as_text(&words_of(&["https://a.example/mcp"])), "https://a.example/mcp");
    }
}
