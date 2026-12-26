//! How the person learns what an agent's app may do and what is in its code, before they keep it.

use os_core::{Capability, ServiceInfo, tr, tr_with, translation};

/// What an app may do, in words that go on after "It can".
pub fn abilities(capabilities: &[Capability], services: &[String]) -> String {
    let words = capabilities.iter().map(|capability| match capability {
        Capability::FsRead => tr("read files"),
        Capability::FsWrite => tr("write files"),
        Capability::FsDelete => tr("delete files"),
        Capability::Shell => tr("run commands"),
        Capability::AskAgent => tr("ask the agent"),
        Capability::Web => tr("use the web"),
        Capability::Mail => tr("read and change your mail"),
        Capability::Chat => tr("chat with other people"),
        Capability::Desktop => tr("control windows"),
    });
    let mut words: Vec<String> = words.map(String::from).collect();
    if !services.is_empty() {
        words.push(tr_with("use {services}", &[("services", &services.join(", "))]));
    }
    if words.is_empty() { tr("only show things").into() } else { words.join(", ") }
}

/// Everything that a shared app may do, one by one, each with what SalmOS does about it.
pub fn permissions(
    capabilities: &[Capability],
    tools: &[String],
    services: &[ServiceInfo],
) -> Vec<(String, String)> {
    let known = capabilities.iter().map(|capability| match capability {
        Capability::FsRead => (
            tr("Read the files in your SalmOS folder"),
            tr("You are asked only before a private file"),
        ),
        Capability::FsWrite => (
            tr("Write files in your SalmOS folder"),
            tr("You are asked, because the app is not from you or your agent"),
        ),
        Capability::FsDelete => {
            (tr("Delete files in your SalmOS folder"), tr("You are asked first"))
        }
        Capability::Shell => (tr("Run commands on this computer"), tr("You are asked first")),
        Capability::AskAgent => {
            (tr("Ask the agent for something"), tr("The agent is told that it is not from you"))
        }
        Capability::Web => (tr("Use the web"), tr("You are asked first")),
        Capability::Mail => (tr("Read and change your mail"), tr("Only the app Mail can")),
        Capability::Chat => {
            (tr("Chat with other people"), tr("This is refused, because only SalmIRC can do it"))
        }
        Capability::Desktop => (
            tr("Open windows, move them and send them messages"),
            tr("You are asked before it closes one or changes a task"),
        ),
    });
    let mut lines: Vec<(String, String)> =
        known.map(|(what, rule)| (what.into(), rule.into())).collect();
    lines.extend(tools.iter().map(|tool| {
        let found = services.iter().find_map(|it| Some((it, it.service.tool(tool)?)));
        let Some((info, tool)) = found else {
            return (
                tr_with("Use {tool}", &[("tool", &tool)]),
                tr("SalmOS doesn't know this, so it is refused").into(),
            );
        };
        let name = &info.service.name;
        let rule = match info.is_connected {
            true => tr("You are asked first").into(),
            false => tr_with(
                "Only after you connect {name} in Settings, and you are asked first",
                &[("name", &name)],
            ),
        };
        (format!("{name}: {}", for_people(&tool.about)), rule)
    }));
    if lines.is_empty() {
        let rule = tr("It reaches no file, no other window and no website");
        lines.push((tr("Only show things").into(), rule.into()));
    }
    lines
}

/// What a tool does, without the examples and hints for models.
pub fn for_people(about: &str) -> &str {
    let about = translation(about).unwrap_or(about);
    let end = [", such as", ". "].iter().filter_map(|it| about.find(it)).min();
    &about[..end.unwrap_or(about.len())]
}
