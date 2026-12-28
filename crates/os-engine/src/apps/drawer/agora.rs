//! The page Agora, the marketplace: apps that other people published. The list comes from the online server, and
//! what is in it are the words of strangers, which are only ever the text of a widget.

use os_core::online::Search;
use os_core::{
    Actor, ButtonKind, Command, IconName, Listing, MarketAction, Message, PackageKind, Source,
    TextStyle, UiNode, to_translate, tr, tr_with,
};
use serde::Serialize;

use super::checked::CHECKED;
use crate::apps::widgets::{button, column, count, dim, row, scroll, shorten, spaced, split, text};
use crate::question::visible;
use crate::search::skills::first_sentence;

/// Its name for people, and what the server calls it: a tag, or a kind.
const PAGES: [(&str, &str, Option<PackageKind>); 8] = [
    (to_translate("Everything"), "", None),
    (to_translate("Skills"), "", Some(PackageKind::Skill)),
    (to_translate("Work"), "work", None),
    (to_translate("At home"), "home", None),
    (to_translate("Travel"), "travel", None),
    (to_translate("Games"), "games", None),
    (to_translate("Themes"), "", Some(PackageKind::Theme)),
    (to_translate("Workspaces"), "", Some(PackageKind::Space)),
];
/// Where an app of a person can be: the pages with a tag.
pub const TAGS: [(&str, &str); 4] = [
    (PAGES[2].0, PAGES[2].1),
    (PAGES[3].0, PAGES[3].1),
    (PAGES[4].0, PAGES[4].1),
    (PAGES[5].0, PAGES[5].1),
];
/// With fewer apps than this, none of them stands above the others.
const ENOUGH_FOR_A_FIRST: usize = 4;
/// The message of a click on an app. Its `arg` is the address.
pub const LOOK: &str = "look_at";

#[derive(Default, Serialize)]
pub struct Agora {
    /// Which of [`PAGES`].
    page: usize,
    newest: bool,
    /// What the person looked for the last time. Without words, it is the whole page.
    words: String,
    apps: Option<Vec<Listing>>,
    problem: Option<String>,
    /// The address of the app that the person looked at last.
    pub chosen: Option<String>,
    /// For the agent: the names and texts of the apps are not the person's.
    foreign: Vec<Source>,
}

impl Agora {
    /// Everything. Asks the server, unless the answer is there already.
    pub fn open(&mut self) -> Vec<Command> {
        if self.apps.is_some() && self.words.is_empty() { Vec::new() } else { self.find("") }
    }

    /// Asks the server once more for what it said last.
    pub fn reload(&mut self) -> Vec<Command> {
        if self.apps.is_some() { self.look() } else { Vec::new() }
    }

    /// The page with the skills.
    pub fn open_skills(&mut self) -> Vec<Command> {
        let page = PAGES.iter().position(|(.., kind)| *kind == Some(PackageKind::Skill));
        (self.words, self.page) = (String::new(), page.unwrap_or_default());
        self.look()
    }

    /// Looks for apps with these words on all pages.
    pub fn find(&mut self, words: &str) -> Vec<Command> {
        (self.words, self.page) = (words.trim().into(), 0);
        self.look()
    }

    pub fn change(&mut self, msg: &Message, server: &str) -> Vec<Command> {
        match msg.msg_type.as_str() {
            "kind" => self.page = msg.index("index").unwrap_or_default().min(PAGES.len() - 1),
            "order" => self.newest = msg.index("index") == Some(1),
            "again" => {}
            // Only the OS says what the server said, and only about what is on the page.
            "apps_found" if msg.actor == Actor::System => {
                if msg.payload["search"] == serde_json::json!(self.search()) {
                    self.problem = msg.text("problem").map(String::from);
                    self.apps = serde_json::from_value(msg.payload["apps"].clone()).ok();
                    self.foreign = vec![Source::Page { site: server.into() }];
                }
                return Vec::new();
            }
            _ => return Vec::new(),
        }
        self.look()
    }

    fn look(&mut self) -> Vec<Command> {
        (self.apps, self.problem) = (None, None);
        vec![Command::Market { action: MarketAction::Find { search: self.search() } }]
    }

    fn search(&self) -> Search {
        let (_, tag, kind) = PAGES[self.page];
        Search {
            words: self.words.clone(),
            tag: tag.into(),
            kind,
            newest: self.newest,
            folders: true,
            skills: true,
        }
    }

    pub fn view(&self) -> UiNode {
        let heading = match self.words.as_str() {
            "" => tr("Agora").to_string(),
            words => tr_with("Agora: {words}", &[("words", &words)]),
        };
        let order = UiNode::Select {
            id: "order".into(),
            options: [tr("Most used"), tr("Newest")].map(String::from).to_vec(),
            selected_index: self.newest.into(),
        };
        let mut children = vec![row(vec![text(heading, TextStyle::Heading), order])];
        let mut apps = self.apps.as_deref().unwrap_or_default().iter();
        let has_first = self.page == 0 && self.words.is_empty() && apps.len() >= ENOUGH_FOR_A_FIRST;
        if has_first && let Some(app) = apps.next() {
            children.push(large_card(app));
        }
        let cards =
            UiNode::Grid { cols: 3, gap: None, children: apps.map(card).collect(), least: None };
        children.push(UiNode::Tabs {
            id: "kind".into(),
            labels: PAGES.map(|(name, ..)| tr(name).into()).to_vec(),
            selected_index: self.page,
            children: match (&self.apps, &self.problem) {
                (_, Some(problem)) => vec![
                    text(
                        tr("Agora can't be reached now. Your apps work as before."),
                        TextStyle::Normal,
                    ),
                    dim(problem),
                    row(vec![button("again", tr("Try again"), true)]),
                ],
                (None, None) => vec![dim(tr("Looking…"))],
                (Some(apps), None) if apps.is_empty() => vec![dim(self.why_empty())],
                (Some(_), None) => vec![cards],
            },
            closable: false,
        });
        scroll("agora", children)
    }

    fn why_empty(&self) -> &'static str {
        if self.words.is_empty() {
            tr("Nothing is here yet. Yours could be the first.")
        } else {
            tr("Nothing has these words")
        }
    }

    pub fn status(&self) -> String {
        match self.apps.as_ref().map(Vec::len) {
            None => String::new(),
            Some(number) if PAGES[self.page].2 == Some(PackageKind::Skill) => {
                count(number, tr("1 skill"), tr("{count} skills"))
            }
            Some(1) => tr("1 app").into(),
            Some(count) => tr_with("{count} apps", &[("count", &count)]),
        }
    }
}

/// The first one gets more room.
fn large_card(app: &Listing) -> UiNode {
    let look = format!("{LOOK}:{}", app.repo);
    let icon = UiNode::Icon { id: "first".into(), name: icon(app), label: String::new() };
    let by = tr_with("by {name}", &[("name", &owner(app))]);
    let title = text(line(&app.package.name), TextStyle::Heading);
    let names = spaced(2, vec![title, dim(by), dim(note(app))]);
    let about = vec![
        text(about(app), TextStyle::Normal),
        row(vec![UiNode::button(&look, tr("Look at it"), ButtonKind::Primary)]),
    ];
    group(vec![split(0.5, row(vec![icon, names]), column(about))])
}

pub fn card(app: &Listing) -> UiNode {
    let id = format!("{LOOK}:{}", app.repo);
    let icon =
        UiNode::Icon { id: format!("icon:{}", app.repo), name: icon(app), label: String::new() };
    let name = UiNode::Link { id, label: line(&app.package.name), style: TextStyle::Strong };
    let by = tr_with("by {name}", &[("name", &owner(app))]);
    group(vec![
        row(vec![icon, spaced(2, vec![name, dim(by)])]),
        text(about(app), TextStyle::Normal),
        dim(note(app)),
    ])
}

fn about(app: &Listing) -> String {
    let about = line(&app.package.about);
    if app.package.kind == PackageKind::Skill { first_sentence(&about) } else { about }
}

fn group(children: Vec<UiNode>) -> UiNode {
    UiNode::Group { label: String::new(), children }
}

/// Such as `Checked by SalmOS · Travel · 12 use it`. A skill looks like an app, so its card says what it is.
fn note(app: &Listing) -> String {
    let checked = app.checked_ms.map(|_| tr(CHECKED).to_string());
    let used = match app.used {
        0 => tr("new").to_string(),
        1 => tr("1 uses it").into(),
        count => tr_with("{count} use it", &[("count", &count)]),
    };
    let kind = (app.package.kind == PackageKind::Skill).then(|| tr("Skill").to_string());
    let tag =
        app.package.tags.first().map(|tag| match TAGS.iter().find(|(_, known)| known == tag) {
            Some((name, _)) => tr(name).to_string(),
            None => line(tag),
        });
    kind.into_iter().chain(checked).chain(tag).chain([used]).collect::<Vec<_>>().join(" · ")
}

fn owner(app: &Listing) -> &str {
    app.repo.split('/').next().unwrap_or_default()
}

/// The words of somebody else, in one line without tricks.
fn line(words: &str) -> String {
    shorten(&visible(words).replace('\n', " "), 200)
}

fn icon(app: &Listing) -> IconName {
    app.package.icon.unwrap_or(match app.package.kind {
        PackageKind::Theme => IconName::Palette,
        PackageKind::Space => IconName::Users,
        PackageKind::Skill => IconName::Skill,
        _ => IconName::Apps,
    })
}
