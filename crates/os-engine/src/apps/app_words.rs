//! How the person learns what an agent's app may do and what is in its code, before they keep it.

use os_core::package::Address;
use os_core::{Capability, IconName, May, PackageSource, ServiceInfo, tr, tr_with, translation};

use crate::services::title_of;

/// What an app may do, in words that go on after "It can".
pub fn abilities(may: &May) -> String {
    let words = may.capabilities.iter().map(|capability| match capability {
        Capability::FsRead => tr("read files"),
        Capability::FsWrite => tr("write files"),
        Capability::FsDelete => tr("delete files"),
        Capability::Shell => tr("run commands"),
        Capability::AskAgent => tr("ask the agent"),
        Capability::Web => tr("use the web"),
        Capability::Mail => tr("read and change your mail"),
        Capability::ShowMail => tr("show letters of Mail, without reading them"),
        Capability::ShowApps => tr("show other apps, without reading them"),
        Capability::Chat => tr("chat with other people"),
        Capability::Desktop => tr("control windows"),
    });
    let mut words: Vec<String> = words.map(String::from).collect();
    if !may.services.is_empty() {
        words.push(tr_with("use {services}", &[("services", &may.services.join(", "))]));
    }
    let sites: Vec<&str> =
        may.sites.iter().map(|site| site.as_str()).filter(|it| *it != "*").collect();
    if !sites.is_empty() {
        words.push(tr_with("get data from {site}", &[("site", &sites.join(", "))]));
    }
    if may.takes_sites() {
        words.push(tr("get data from websites that you add").into());
    }
    if words.is_empty() { tr("only show things").into() } else { words.join(", ") }
}

/// The branch, tag or commit in the address of an app, short enough for a line. `None` for the main branch.
pub fn version_in(source: &PackageSource) -> Option<String> {
    let PackageSource::Repo { repo, .. } = source else { return None };
    let address = Address::read(repo).filter(|it| !it.version.is_empty())?;
    let letters = if address.has_whole_commit() { 7 } else { address.version.len() };
    Some(address.version.chars().take(letters).collect())
}

/// One line of the table "What it may do | Where".
pub struct Permission {
    pub icon: IconName,
    pub what: String,
    /// Where it may do that, and when the person is asked.
    pub limit: String,
    /// Both in a few words, for a list with one row for each. `None` when they are short already.
    pub brief: Option<(String, String)>,
    /// SalmOS doesn't ask each time, because the person agrees to that once.
    pub is_free: bool,
    /// The words of [`May`] that stand for it.
    pub words: Vec<String>,
}

/// Everything that an app from somebody else may do, one by one.
pub fn permissions(may: &May, services: &[ServiceInfo]) -> Vec<Permission> {
    let mut lines: Vec<Permission> = Vec::new();
    let mut add = |icon, what: &str, limit: &str, words: &[Capability]| {
        let words = words.iter().map(|it| it.name()).collect();
        let (what, limit) = (what.into(), limit.into());
        lines.push(Permission { icon, what, limit, brief: None, is_free: false, words });
    };
    let has = |capability| may.capabilities.contains(&capability);
    let place = place_of(may);
    let asks = tr("asks you each time");
    let (read, write) = (Capability::FsRead, Capability::FsWrite);
    // The person agrees to that once, see `was_agreed` in [`crate::permissions`].
    let free = tr("without a question each time");
    let writes = if may.folders.is_empty() { place.clone() } else { format!("{place}, {free}") };
    match (has(read), has(write)) {
        (true, true) => {
            add(IconName::Folder, tr("Read and write files"), &writes, &[read, write]);
        }
        (true, false) => add(IconName::Folder, tr("Read files"), &place, &[read]),
        (false, true) => add(IconName::Folder, tr("Write files"), &writes, &[write]),
        (false, false) => {}
    }
    if has(Capability::FsDelete) {
        let limit = format!("{place}, {asks}");
        add(IconName::Trash, tr("Delete files"), &limit, &[Capability::FsDelete]);
    }
    // A command could reach every folder.
    let of_shell =
        if may.folders.is_empty() { asks } else { tr("never, because it keeps to its folders") };
    for (capability, icon, what, limit) in [
        (Capability::Shell, IconName::Terminal, tr("Run commands on this computer"), of_shell),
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
            Capability::ShowMail,
            IconName::Mail,
            tr("Show letters of Mail in its window"),
            tr("you see them there, and the app itself can't read them"),
        ),
        (
            Capability::ShowApps,
            IconName::Apps,
            tr("Show other apps in its window"),
            tr("it says what they show, and gets nothing back"),
        ),
        (
            Capability::Chat,
            IconName::Chat,
            tr("Chat with other people"),
            tr("never, only SalmIRC can"),
        ),
    ] {
        if has(capability) {
            add(icon, what, limit, &[capability]);
        }
    }
    for line in &mut lines {
        let is = |capability: Capability| line.words.contains(&capability.name());
        if is(Capability::AskAgent) {
            line.brief = Some((tr("Ask your agent").into(), tr("not in your name").into()));
        } else if is(read) || is(write) {
            line.is_free = is(write) && !may.folders.is_empty();
            let place = if may.folders.is_empty() { tr("your SalmOS folder") } else { &place };
            line.brief = Some((line.what.clone(), place.into()));
        }
    }
    lines.extend(may.sites.iter().map(|site| {
        let one = May { sites: vec![site.clone()], ..May::default() };
        let is_open = one.takes_sites();
        let (what, limit, brief) = if is_open {
            let brief = (tr("Get data from websites"), tr("only those you add").into());
            let what = tr("Get data from websites that you add");
            (what, tr("asks you about each new one").into(), brief)
        } else {
            let only = tr_with("only from {site}", &[("site", &site)]);
            let what = tr("Get data from a website");
            (what, format!("{only}, {free}"), (tr("Get data from websites"), site.to_string()))
        };
        Permission {
            icon: IconName::Globe,
            what: what.into(),
            limit,
            brief: Some((brief.0.into(), brief.1)),
            is_free: !is_open,
            words: one.words(),
        }
    }));
    lines.extend(may.services.iter().map(|tool| of_tool(tool, services)));
    if lines.is_empty() {
        lines.push(Permission {
            icon: IconName::Check,
            what: tr("Nothing outside of its window").into(),
            limit: tr("no file, no other window and no website").into(),
            brief: None,
            is_free: false,
            words: Vec::new(),
        });
    }
    lines
}

fn of_tool(tool: &str, services: &[ServiceInfo]) -> Permission {
    let line = |what: String, limit: String| Permission {
        icon: IconName::Link,
        what,
        limit,
        brief: None,
        is_free: false,
        words: vec![tool.into()],
    };
    let found = services.iter().find_map(|it| Some((it, it.service.tool(tool)?)));
    let Some((info, tool)) = found else {
        let what = tr_with("Use {tool}", &[("tool", &tool)]);
        return line(what, tr("never, SalmOS doesn't know this").into());
    };
    let name = &info.service.name;
    let limit = match (info.is_connected, tool.only_reads) {
        (true, true) => tr("asks you once for all that it reads there").into(),
        (true, false) => tr("asks you each time").into(),
        (false, true) => tr_with(
            "after you connect {name}, and asks you once for all that it reads there",
            &[("name", &name)],
        ),
        (false, false) => {
            tr_with("after you connect {name}, and asks you each time", &[("name", &name)])
        }
    };
    line(format!("{name}: {}", title_of(&info.service, tool)), limit)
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
