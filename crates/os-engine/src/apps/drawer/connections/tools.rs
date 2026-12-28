//! What a connection can do, and what the person lets it do without a question.

use os_core::{
    IconName, MenuItem, ServiceInfo, ServiceTool, Settings, TextStyle, Tone, UiNode, WidgetMenu,
    tr, tr_with,
};

use super::page::program;
use super::stage::{Stage, name, stage};
use crate::apps::drawer::Drawer;
use crate::apps::drawer::mine::titled;
use crate::apps::widgets::{
    button, column, count, dim, icon_list, row, scroll, shorten, split, text,
};
use crate::question::visible;
use crate::services::{argument_names, is_on, title_of};

/// With more tools than this, the field at the top filters them.
const MANY: usize = 12;
/// How much of what a server says is on the page.
const MAX_WORDS: usize = 700;
const MAX_TITLE: usize = 60;

/// What the person lets a tool do.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum May {
    Off,
    Ask,
    Run,
}

impl May {
    /// SalmOS knows what the tools of its own services do, so nobody is asked in vain, or not asked at all. With an
    /// added server that is the choice of the person, but what changes something always asks.
    pub fn choices(tool: &ServiceTool) -> &'static [May] {
        match (&tool.said, tool.only_reads) {
            (Some(said), _) if said.changes => &[May::Off, May::Ask],
            (Some(_), _) => &[May::Off, May::Ask, May::Run],
            (None, true) => &[May::Off, May::Run],
            (None, false) => &[May::Off, May::Ask],
        }
    }

    fn now(tool: &ServiceTool, settings: &Settings) -> May {
        match (is_on(settings, tool), tool.only_reads) {
            (false, _) => May::Off,
            (true, true) => May::Run,
            (true, false) => May::Ask,
        }
    }

    fn in_words(self) -> &'static str {
        match self {
            May::Off => tr("Off"),
            May::Ask => tr("Ask me each time"),
            May::Run => tr("Run without asking"),
        }
    }
}

pub fn has_many(info: &ServiceInfo) -> bool {
    info.service.tools.len() > MANY
}

/// The person let this tool run, and then the server changed it.
fn was_changed(tool: &ServiceTool, settings: &Settings) -> bool {
    !tool.only_reads && settings.tools_that_read.contains_key(&tool.id)
}

fn only_reads(tool: &ServiceTool) -> bool {
    tool.said.as_ref().map_or(tool.only_reads, |said| said.only_reads)
}

impl Drawer {
    /// The tools that only read and those that change something, as SalmOS knows it or as the server says.
    pub fn lists<'a>(&self, info: &'a ServiceInfo) -> (Vec<&'a ServiceTool>, Vec<&'a ServiceTool>) {
        let words =
            if has_many(info) { self.model.words.trim().to_lowercase() } else { String::new() };
        let has =
            |tool: &&ServiceTool| title_of(&info.service, tool).to_lowercase().contains(&words);
        info.service.tools.iter().filter(has).partition(|tool| only_reads(tool))
    }

    pub fn chosen_tool<'a>(&self, info: &'a ServiceInfo) -> Option<&'a ServiceTool> {
        let (reads, changes) = self.lists(info);
        let mut all = reads.into_iter().chain(changes);
        let chosen = self.model.connections.tool.as_ref();
        all.clone().find(|tool| Some(&tool.id) == chosen).or_else(|| all.next())
    }

    /// The tools that their server calls harmless, as long as the person has not decided about them.
    pub fn claimed<'a>(&self, info: &'a ServiceInfo) -> Vec<&'a ServiceTool> {
        let settings = &self.system.settings;
        let is_open = |tool: &&ServiceTool| {
            tool.said.is_some()
                && only_reads(tool)
                && !settings.tools.contains_key(&tool.id)
                && !settings.tools_that_read.contains_key(&tool.id)
        };
        info.service.tools.iter().filter(is_open).collect()
    }

    /// The page with `above` over the lists at the left, and the chosen tool at the right, always in view.
    pub fn with_tools(&self, info: &ServiceInfo, above: Vec<UiNode>) -> UiNode {
        let name = name(info);
        let mut parts = above;
        if stage(info, &self.system) == Stage::Works {
            parts.extend(self.claims(info, &name));
        }
        let (reads, changes) = self.lists(info);
        let is_added = info.service.added().is_some();
        let says_nothing = is_added && !info.service.tools.iter().any(only_reads);
        let first = if is_added {
            tr_with("Only reads, says {name}", &[("name", &name)])
        } else {
            tr("Only reads").into()
        };
        let second = match (is_added, says_nothing) {
            (_, true) => tr("Its tools"),
            (true, _) => tr("Can change something"),
            (false, _) => tr("Changes something"),
        };
        let chosen = self.chosen_tool(info);
        let changing = if says_nothing { IconName::File } else { IconName::Pencil };
        for (id, label, tools, usual) in [
            ("reads", first.as_str(), &reads, IconName::File),
            ("changes", second, &changes, changing),
        ] {
            if !tools.is_empty() {
                parts.push(titled(label, vec![self.list(id, info, tools, chosen, usual)]));
            }
        }
        if chosen.is_none() {
            parts.push(dim(tr("No tool has these words")));
        }
        parts.push(dim(tr(
            "What the agent reads goes to the company of your model. Others can write things there to \
             trick it, so after reading it asks before it changes a file or sends something.",
        )));
        if let Some(added) = info.service.added().filter(|added| added.is_program) {
            parts.push(program(&added.place, false));
        }
        let right = chosen.map_or_else(|| dim(""), |tool| self.about_tool(info, tool));
        split(0.56, scroll("one", parts), right)
    }

    /// One click for all that the server says to be harmless.
    fn claims(&self, info: &ServiceInfo, name: &str) -> Option<UiNode> {
        let claimed = self.claimed(info).len();
        if claimed == 0 {
            return None;
        }
        let all = info.service.tools.len();
        let values: [(&str, &dyn std::fmt::Display); 3] =
            [("name", &name), ("count", &claimed), ("all", &all)];
        Some(UiNode::Group {
            label: String::new(),
            children: vec![
                text(
                    tr_with("{name} says that {count} of its {all} tools only read", &values),
                    TextStyle::Strong,
                ),
                dim(tr_with(
                    "SalmOS can't check that. If you trust {name}, your agent doesn't have to ask you for these.",
                    &values,
                )),
                row(vec![button(
                    "believe_all",
                    &count(claimed, tr("Let this one run"), tr("Let these {count} run")),
                    true,
                )]),
            ],
        })
    }

    fn list(
        &self,
        id: &str,
        info: &ServiceInfo,
        tools: &[&ServiceTool],
        chosen: Option<&ServiceTool>,
        usual: IconName,
    ) -> UiNode {
        let works = stage(info, &self.system) == Stage::Works;
        let settings = &self.system.settings;
        let title = |tool: &ServiceTool| shorten(&title_of(&info.service, tool), MAX_TITLE);
        let rows = tools.iter().map(|tool| (icon_of(tool.name()).unwrap_or(usual), title(tool)));
        let selected = tools.iter().position(|tool| Some(&tool.id) == chosen.map(|it| &it.id));
        let mut list = icon_list(id, rows, selected);
        if let UiNode::List { notes, tones, .. } = &mut list {
            let state = |tool: &&ServiceTool| match May::now(tool, settings) {
                May::Off => (tr("off").to_string(), Tone::Neutral),
                // It does neither before the service is connected.
                _ if !works => (String::new(), Tone::Neutral),
                May::Ask if was_changed(tool, settings) => {
                    (tr("changed, asks").into(), Tone::Warning)
                }
                May::Ask => (tr("asks").into(), Tone::Neutral),
                May::Run => (tr("runs").into(), Tone::Neutral),
            };
            (*notes, *tones) = tools.iter().map(state).unzip();
        }
        // Without a column around it, a list at the left counts as a menu and gets narrow.
        column(vec![list])
    }

    fn about_tool(&self, info: &ServiceInfo, tool: &ServiceTool) -> UiNode {
        let settings = &self.system.settings;
        let name = name(info);
        let mut parts =
            vec![text(shorten(&title_of(&info.service, tool), MAX_TITLE), TextStyle::Heading)];
        if tool.said.is_some() {
            let words = shorten(visible(&tool.about).trim(), MAX_WORDS);
            if !words.is_empty() {
                parts.push(text(format!("“{words}”"), TextStyle::Normal));
                parts.push(dim(tr_with("In the words of {name}.", &[("name", &name)])));
            }
            let names = argument_names(tool);
            if !names.is_empty() {
                let names = shorten(&names.join(", "), MAX_WORDS / 2);
                parts.push(dim(tr_with("It takes: {names}", &[("names", &names)])));
            }
        }
        let choices = May::choices(tool);
        let now = May::now(tool, settings);
        parts.push(UiNode::Radio {
            id: "tool_may".into(),
            options: choices.iter().map(|may| may.in_words().into()).collect(),
            selected_index: choices.iter().position(|may| *may == now).unwrap_or(0),
        });
        if was_changed(tool, settings) {
            parts.push(dim(tr_with(
                "{name} has changed this tool. Your yes was for the old one, so it asks again.",
                &[("name", &name)],
            )));
        }
        if tool.said.as_ref().is_some_and(|said| said.changes) {
            parts.push(dim(tr_with(
                "{name} says that it changes something, so it always asks.",
                &[("name", &name)],
            )));
        }
        parts.push(dim(if only_reads(tool) && tool.said.is_none() {
            tr("It changes nothing.")
        } else if now == May::Run {
            tr("Your agent uses it without asking you. An app still asks you once.")
        } else if only_reads(tool) {
            tr("When it asks, you see all of what it would send.")
        } else {
            tr("When it asks, you see all of what it would send. Undo can't take it back.")
        }));
        scroll("chosen", parts)
    }

    /// The choices for a right click on a tool.
    pub fn tool_menus(&self) -> Vec<WidgetMenu> {
        let tool = self.open_connection().and_then(|info| self.chosen_tool(info));
        let Some(tool) = tool else { return Vec::new() };
        let icon = |may: &May| match may {
            May::Off => IconName::Stop,
            May::Ask => IconName::Question,
            May::Run => IconName::Play,
        };
        let items = || {
            let choices = May::choices(tool).iter().enumerate();
            let item = |(index, may): (usize, &May)| {
                MenuItem::new(format!("tool_may:{index}"), may.in_words(), icon(may))
            };
            choices.map(item).collect()
        };
        ["reads", "changes"].map(|list| WidgetMenu::new(list, items())).to_vec()
    }
}

/// A picture for what a tool does, from its name alone.
fn icon_of(name: &str) -> Option<IconName> {
    const PICTURES: [(&[&str], IconName); 11] = [
        (&["search", "find", "query"], IconName::Search),
        (&["delete", "remove", "trash"], IconName::Trash),
        (&["create", "add", "new", "insert"], IconName::Plus),
        (&["update", "edit", "write", "set", "rename"], IconName::Pencil),
        (&["comment", "message", "chat", "reply"], IconName::Chat),
        (&["move", "send", "push"], IconName::Forward),
        (&["copy", "duplicate"], IconName::Copy),
        (&["user", "users", "team", "teams", "member", "members"], IconName::Users),
        (&["event", "events", "calendar", "time", "date"], IconName::Calendar),
        (&["table", "tables", "database", "sql", "schema"], IconName::Table),
        (&["run", "execute", "start"], IconName::Terminal),
    ];
    let name = name.to_lowercase();
    let has = |words: &[&str]| {
        name.split(|it: char| !it.is_ascii_alphanumeric()).any(|word| words.contains(&word))
    };
    PICTURES.iter().find(|(words, _)| has(words)).map(|(_, icon)| *icon)
}
