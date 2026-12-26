//! How the person learns what an agent's app may do and what is in its code, before they keep it.

use os_core::{Capability, ServiceInfo};

/// What an app may do, in words that go on after "It can".
pub fn abilities(capabilities: &[Capability], services: &[String]) -> String {
    let words = capabilities.iter().map(|capability| match capability {
        Capability::FsRead => "read files",
        Capability::FsWrite => "write files",
        Capability::FsDelete => "delete files",
        Capability::Shell => "run commands",
        Capability::AskAgent => "ask the agent",
        Capability::Web => "use the web",
        Capability::Desktop => "control windows",
    });
    let mut words: Vec<String> = words.map(String::from).collect();
    if !services.is_empty() {
        words.push(format!("use {}", services.join(", ")));
    }
    if words.is_empty() { "only show things".into() } else { words.join(", ") }
}

/// Everything that a shared app may do, one by one, each with what SalmOS does about it.
pub fn permissions(
    capabilities: &[Capability],
    tools: &[String],
    services: &[ServiceInfo],
) -> Vec<(String, String)> {
    let known = capabilities.iter().map(|capability| match capability {
        Capability::FsRead => {
            ("Read the files in your SalmOS folder", "You are asked only before a private file")
        }
        Capability::FsWrite => (
            "Write files in your SalmOS folder",
            "You are asked, because the app is not from you or your agent",
        ),
        Capability::FsDelete => ("Delete files in your SalmOS folder", "You are asked first"),
        Capability::Shell => ("Run commands on this computer", "You are asked first"),
        Capability::AskAgent => {
            ("Ask the agent for something", "The agent is told that it is not from you")
        }
        Capability::Web => ("Use the web", "You are asked first"),
        Capability::Desktop => (
            "Open windows, move them and send them messages",
            "You are asked before it closes one or changes a task",
        ),
    });
    let mut lines: Vec<(String, String)> =
        known.map(|(what, rule)| (what.into(), rule.into())).collect();
    lines.extend(tools.iter().map(|tool| {
        let found = services.iter().find_map(|it| Some((it, it.service.tool(tool)?)));
        let Some((info, tool)) = found else {
            return (format!("Use {tool}"), "SalmOS doesn't know this, so it is refused".into());
        };
        let name = &info.service.name;
        let rule = match info.is_connected {
            true => "You are asked first".into(),
            false => format!("Only after you connect {name} in Settings, and you are asked first"),
        };
        (format!("{name}: {}", for_people(&tool.about)), rule)
    }));
    if lines.is_empty() {
        let rule = "It reaches no file, no other window and no website";
        lines.push(("Only show things".into(), rule.into()));
    }
    lines
}

/// What a tool does, without the examples and hints for models.
pub fn for_people(about: &str) -> &str {
    let end = [", such as", ". "].iter().filter_map(|it| about.find(it)).min();
    &about[..end.unwrap_or(about.len())]
}
