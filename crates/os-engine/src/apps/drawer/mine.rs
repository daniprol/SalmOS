//! The apps on a shelf, and everything about the selected one.

use os_core::{
    ButtonKind, Command, IconName, May, SavedApp, Source, TextStyle, UiNode, tr, tr_with,
};

use serde_json::json;

use super::Drawer;
use super::choosing::Item;
use crate::apps::app_words::{permissions, version_in};
use crate::apps::widgets::{
    button, checkbox, dim, input, row, scroll, shorten, shorten_middle, spaced, table, text,
};
use crate::question::visible;

/// How long an address can be here.
const MAX_ADDRESS: usize = 100;
const MAX_PATH: usize = 44;

impl Drawer {
    pub fn table(&self, selected: &Item) -> UiNode {
        let shown = self.shown();
        let from = |item: &Item| match item {
            Item::App(app) => from_whom(app),
            // They have their own shelf.
            Item::Skill(_) => String::new(),
            Item::Window(_) => tr("your agent").into(),
        };
        let mark = |item: &Item| match item {
            Item::App(SavedApp { installed: Some(app), .. }) if self.is_checked(app) => {
                tr("by SalmOS").into()
            }
            _ => String::new(),
        };
        table(
            "pick",
            &[tr("Name"), tr("From"), tr("Checked")],
            shown.iter().map(|item| vec![item.title().into(), from(item), mark(item)]).collect(),
            shown.iter().map(Item::icon).collect(),
            shown.iter().position(|item| item.id() == selected.id()),
        )
    }

    /// The selected app and what can be done with it.
    pub fn about(&self, item: &Item) -> UiNode {
        let lines = match item {
            Item::App(app) => vec![dim(origin(app))],
            Item::Skill(_) => Vec::new(),
            Item::Window(_) => vec![dim(tr("Gone when you close it"))],
        };
        let mut children = vec![head(item.icon(), item.title(), lines)];
        match item {
            Item::App(app) => children.extend(self.details(app)),
            Item::Skill(_) => {}
            Item::Window(_) => children.push(row(vec![
                UiNode::button("save", tr("Save"), ButtonKind::Primary),
                button("show", tr("Show"), true),
            ])),
        }
        scroll("about", children)
    }

    fn details(&self, app: &SavedApp) -> Vec<UiNode> {
        let mut nodes = vec![row(vec![
            UiNode::button("open", tr("Open"), ButtonKind::Primary),
            UiNode::icon_button("share", IconName::Share, tr("Share it"), true),
            UiNode::icon_button("remove", IconName::Trash, tr("Remove"), true),
        ])];
        if let Some(about) = app.installed.as_ref().map(|it| &it.about).filter(|it| !it.is_empty())
        {
            nodes.push(text(visible(about), TextStyle::Normal));
        }
        let subject = app.into();
        nodes.extend(self.findings(&subject));
        nodes.push(titled(tr("What it may do"), self.allowed(app)));
        // Whatever the person's own agent made needs no review of the same agent.
        if let Some(installed) = &app.installed {
            // The mark is not for what somebody changed in it later.
            let source = (!installed.is_changed).then_some(&installed.source);
            nodes.push(self.who_looked(&installed.version, source, &subject, None));
            nodes.extend(self.agent_says(&subject));
        }
        if !app.holds.is_empty() {
            nodes.push(titled(tr("What is in it"), vec![dim(app.holds.clone())]));
        }
        let typed = self.model.new_tags.as_ref().filter(|(id, _)| *id == app.info.id);
        let tags = typed.map_or_else(|| app.tags.join(", "), |(_, tags)| tags.clone());
        let tags = input("tags", &tags, tr("time, kitchen"));
        nodes.push(spaced(6, vec![dim(tr("Tags, with commas")), tags]));
        nodes
    }

    /// Everything that the app would like to do, and whether the person lets it.
    fn allowed(&self, app: &SavedApp) -> Vec<UiNode> {
        let now = app.may.words();
        let lines = permissions(&all_of(app), &self.system.services).into_iter().enumerate();
        let is_agreed = |words: &[String]| words.iter().all(|word| app.agreed.contains(word));
        let mut nodes: Vec<UiNode> = lines
            .map(|(index, line)| {
                if line.words.is_empty() {
                    return dim(format!("{}: {}", line.what, line.limit));
                }
                let checked = line.words.iter().all(|word| now.contains(word));
                let checkbox = checkbox(&format!("allow:{index}"), &line.what, checked);
                let limit = if is_agreed(&line.words) {
                    tr("without a question, because you said yes").into()
                } else {
                    line.limit
                };
                spaced(2, vec![checkbox, dim(limit)])
            })
            .collect();
        let services = self.system.services.iter().map(|info| &info.service);
        let agreed = services.filter(|it| app.agreed.iter().any(|tool| it.tool(tool).is_some()));
        nodes.extend(agreed.map(|service| {
            let label = tr_with("Ask me again about {service}", &[("service", &service.name)]);
            button(&format!("ask_again:{}", service.id), &label, true)
        }));
        nodes
    }

    /// The person takes back that the app may always read at this service.
    pub fn ask_again(&self, service: &str) -> Vec<Command> {
        let Some(Item::App(app)) = self.selected() else { return Vec::new() };
        self.about_app("os.limit_app", json!({ "may": app.may.words(), "ask_again": service }))
    }

    /// The person clicked on one of these boxes.
    pub fn allow(&self, index: usize, is_allowed: bool) -> Vec<Command> {
        let Some(Item::App(app)) = self.selected() else { return Vec::new() };
        let line = permissions(&all_of(app), &self.system.services).into_iter().nth(index);
        let Some(line) = line else { return Vec::new() };
        let mut words = app.may.words();
        words.retain(|word| !line.words.contains(word));
        if is_allowed {
            words.extend(line.words);
        }
        self.about_app("os.limit_app", json!({ "may": words }))
    }
}

/// What the app asks for, and the websites that the person added.
fn all_of(app: &SavedApp) -> May {
    let mut all = app.asks.clone();
    all.sites.extend(app.may.sites_beyond(&app.asks));
    all
}

/// The picture of an app beside its name and some lines.
pub fn head(icon: IconName, title: &str, lines: Vec<UiNode>) -> UiNode {
    let picture = UiNode::Icon { id: "picture".into(), name: icon, label: String::new() };
    let names = [vec![text(title, TextStyle::Heading)], lines].concat();
    row(vec![picture, spaced(2, names)])
}

/// A small part of a page, with its name above it.
pub fn titled(title: &str, children: Vec<UiNode>) -> UiNode {
    spaced(6, [vec![text(title, TextStyle::Strong)], children].concat())
}

/// In one or two words, for a list.
fn from_whom(app: &SavedApp) -> String {
    match (&app.installed, app.foreign.first()) {
        (Some(installed), _) => installed.source.to_string(),
        (None, Some(source)) => source.to_string(),
        (None, None) => tr("your agent").into(),
    }
}

/// Where the app has something from, and which version it is.
fn origin(app: &SavedApp) -> String {
    let mut from = names_of(&app.foreign);
    if from.is_empty() {
        from = tr("your agent").into();
    }
    let mut words = vec![tr_with("from {source}", &[("source", &from)])];
    if let Some(installed) = &app.installed {
        words.push(tr_with("version {number}", &[("number", &visible(&installed.version))]));
        if let Some(version) = version_in(&installed.source) {
            words.push(match installed.source.address() {
                None => tr_with("stays at {version}", &[("version", &version)]),
                Some(_) => tr_with("branch {branch}", &[("branch", &version)]),
            });
        }
        if installed.is_changed {
            words.push(tr("changed by you").into());
        }
    }
    words.join(" · ")
}

/// An app is from `@ana`, and not from their words.
pub fn names_of(sources: &[Source]) -> String {
    let name = |source: &Source| match source {
        Source::Guest { name } => name.clone(),
        // All of the address, because the end of it is what tells two apps apart.
        Source::Page { site } => shorten(&visible(site), MAX_ADDRESS),
        Source::File { path } => shorten_middle(&visible(path), MAX_PATH),
        other => other.to_string(),
    };
    let names: Vec<String> = sources.iter().map(name).collect();
    names.join(", ")
}
