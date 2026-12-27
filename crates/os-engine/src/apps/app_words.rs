//! How the person learns what an agent's app may do and what is in its code, before they keep it.

use os_core::{Capability, IconName, May, ServiceInfo, tr, tr_with, translation};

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

/// One line of the table "What it may do | Where": the second text is always the limit.
pub type Permission = (IconName, String, String);

/// Everything that an app from somebody else may do, one by one.
pub fn permissions(may: &May, services: &[ServiceInfo]) -> Vec<Permission> {
    let mut lines: Vec<Permission> = Vec::new();
    let mut add = |icon, what: &str, limit: &str| lines.push((icon, what.into(), limit.into()));
    let has = |capability| may.capabilities.contains(&capability);
    let files = match (has(Capability::FsRead), has(Capability::FsWrite)) {
        (true, true) => tr("Read and write files"),
        (true, false) => tr("Read files"),
        (false, true) => tr("Write files"),
        (false, false) => "",
    };
    let place = place_of(may);
    if !files.is_empty() {
        add(IconName::Folder, files, &place);
    }
    if has(Capability::FsDelete) {
        add(IconName::Trash, tr("Delete files"), &format!("{place}, {}", tr("asks you each time")));
    }
    let asks = tr("asks you each time");
    for (capability, icon, what, limit) in [
        (Capability::Shell, IconName::Terminal, tr("Run commands on this computer"), asks),
        (Capability::Web, IconName::Globe, tr("Use the web"), asks),
        (
            Capability::AskAgent,
            IconName::Agent,
            tr("Ask the agent for something"),
            tr("the agent is told that it is not from you"),
        ),
        (
            Capability::Desktop,
            IconName::Apps,
            tr("Open windows, move them and send them messages"),
            tr("asks you before it closes one or changes a task"),
        ),
        (
            Capability::Mail,
            IconName::Mail,
            tr("Read and change your mail"),
            tr("never, only the app Mail can"),
        ),
        (
            Capability::Chat,
            IconName::Chat,
            tr("Chat with other people"),
            tr("never, only SalmIRC can"),
        ),
    ] {
        if has(capability) {
            add(icon, what, limit);
        }
    }
    lines.extend(may.services.iter().map(|tool| {
        let found = services.iter().find_map(|it| Some((it, it.service.tool(tool)?)));
        let Some((info, tool)) = found else {
            let what = tr_with("Use {tool}", &[("tool", &tool)]);
            return (IconName::Link, what, tr("never, SalmOS doesn't know this").into());
        };
        let name = &info.service.name;
        let limit = match info.is_connected {
            true => asks.into(),
            false => {
                tr_with("after you connect {name}, and asks you each time", &[("name", &name)])
            }
        };
        (IconName::Link, format!("{name}: {}", for_people(&tool.about)), limit)
    }));
    if lines.is_empty() {
        let limit = tr("no file, no other window and no website");
        lines.push((IconName::Check, tr("Nothing outside of its window").into(), limit.into()));
    }
    lines
}

/// Where an app may use files.
fn place_of(may: &May) -> String {
    match may.folders.as_slice() {
        [] => tr("all of your SalmOS folder").into(),
        folders => tr_with("only in {folders}", &[("folders", &folders.join(", "))]),
    }
}

/// What a tool does, without the examples and hints for models.
pub fn for_people(about: &str) -> &str {
    let about = translation(about).unwrap_or(about);
    let end = [", such as", ". "].iter().filter_map(|it| about.find(it)).min();
    &about[..end.unwrap_or(about.len())]
}
