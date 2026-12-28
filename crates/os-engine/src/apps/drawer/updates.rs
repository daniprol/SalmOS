//! The page with new versions: what the selected app wants more than before, what its author says about it,
//! and what changed in its code. The person takes that version or skips it.

use os_core::{
    Actor, ButtonKind, Command, DiffLine, May, Message, SavedApp, ServiceInfo, TextStyle, UiNode,
    tr, tr_with,
};
use serde::Serialize;
use serde_json::json;

use super::Drawer;
use super::choosing::{Item, Shelf};
use super::importing::{About, Candidate};
use super::mine::{head, titled};
use crate::apps::app_words::{Permission, permissions};
use crate::apps::widgets::{button, dim, icon_list, row, scroll, send, spaced, split, text};
use crate::question::visible;

/// The new version of one app.
#[derive(Serialize)]
pub struct Updating {
    pub app: String,
    /// `None` until the OS has read it.
    pub found: Option<Candidate>,
    #[serde(skip)]
    pub lines: Vec<DiffLine>,
}

impl Drawer {
    /// What the page needs from the OS to show the selected app.
    pub fn read_update(&mut self) -> Vec<Command> {
        let app = match (self.shelf(), self.selected()) {
            (Shelf::Updates, Some(item @ (Item::App(_) | Item::Skill(_)))) => item.id(),
            _ => return Vec::new(),
        };
        self.read_update_of(app)
    }

    fn read_update_of(&mut self, app: String) -> Vec<Command> {
        self.model.update = Some(Updating { app: app.clone(), found: None, lines: Vec::new() });
        vec![Command::ReadUpdate { app }]
    }

    /// The OS has looked for new versions, and these apps have one. The list shows them right after this.
    pub fn found_updates(&mut self, msg: &Message) -> Vec<Command> {
        let apps = msg.payload["apps"].as_array().into_iter().flatten();
        let mut apps = apps.filter_map(|it| it.as_str().map(String::from));
        let is_shown = |update: &Updating| self.updatable().any(|item| item.id() == update.app);
        let has_page = self.model.update.as_ref().is_some_and(is_shown);
        if msg.actor != Actor::System || self.shelf() != Shelf::Updates || has_page {
            return Vec::new();
        }
        apps.next().map(|app| self.read_update_of(app)).unwrap_or_default()
    }

    /// Whether the page waits for the OS. Then an error is about that.
    pub fn is_reading_update(&self) -> bool {
        self.model.update.as_ref().is_some_and(|update| update.found.is_none())
    }

    /// What is on the screen is what the person takes. So only the OS says what is in it.
    pub fn take_update(&mut self, msg: &Message) {
        let Some(update) = &mut self.model.update else { return };
        if msg.actor != Actor::System || msg.text("app") != Some(&update.app) {
            return;
        }
        let part = |name: &str| msg.payload[name].clone();
        let Ok(source) = serde_json::from_value(part("source")) else { return };
        let package = serde_json::from_value(part("package")).map_err(os_core::OsError::from);
        update.lines = serde_json::from_value(part("lines")).unwrap_or_default();
        update.found = Some(Candidate::new(package, source));
    }

    /// The person decided about the version that they see. After that comes the next app.
    pub fn end_update(&mut self, is_taken: bool) -> Vec<Command> {
        let Some(update) = self.model.update.take() else { return Vec::new() };
        let Some(found) = &update.found else { return Vec::new() };
        let mut payload = found.payload();
        payload["version"] = json!(found.package.version);
        payload["app"] = json!(update.app);
        let decision = match is_taken {
            false => "os.skip_update",
            true if matches!(found.about, Ok(About::Skill(_))) => "os.add_skill",
            true => "os.update_app",
        };
        let decision = Some(send(decision, payload));
        let ids = self.shown().into_iter().map(|item| item.id());
        self.model.selected = ids.into_iter().find(|id| *id != update.app);
        let next = if self.model.selected.is_some() { self.read_update() } else { Vec::new() };
        decision.into_iter().chain(next).collect()
    }

    pub fn updates(&self, selected: &Item) -> UiNode {
        let shown = self.shown();
        let rows =
            shown.iter().map(|item| (item.icon(), format!("{}, {}", item.title(), versions(item))));
        let index = shown.iter().position(|item| item.id() == selected.id());
        split(0.34, icon_list("pick", rows, index), self.update_page(selected))
    }

    fn update_page(&self, item: &Item) -> UiNode {
        let source = match item {
            Item::App(app) => app.installed.as_ref().map(|it| it.source.to_string()),
            Item::Skill(skill) => skill.source.as_ref().map(ToString::to_string),
            Item::Window(_) => None,
        };
        let from = tr_with("from {source}", &[("source", &source.unwrap_or_default())]);
        let about = format!("{} · {from}", versions(item));
        let mut parts = vec![head(item.icon(), item.title(), vec![dim(about)])];
        let update = self.model.update.as_ref().filter(|it| it.app == item.id());
        match update.map(|it| (it, it.found.as_ref())) {
            None => parts.push(row(vec![button("look", tr("Look at what is new"), true)])),
            Some((_, None)) => parts.push(dim(tr("Reading the new version…"))),
            Some((update, Some(found))) => {
                let what = match item {
                    Item::App(app) => {
                        parts.extend(found.as_update(app, self));
                        tr("What changed in the code")
                    }
                    _ => {
                        parts.extend(found.as_new_skill(self));
                        tr("What your agent reads now")
                    }
                };
                if !update.lines.is_empty() {
                    let lines = UiNode::Diff { lines: update.lines.clone() };
                    parts.push(titled(what, vec![lines]));
                } else if found.is_compiled {
                    parts.push(dim(tr(
                        "It is a compiled program, so nobody can see what changed in it.",
                    )));
                }
            }
        }
        scroll("new_version", parts)
    }
}

impl Candidate {
    /// Everything about it but the code. What the agent found and what it wants come first, so that nobody misses them.
    fn as_update(&self, app: &SavedApp, drawer: &Drawer) -> Vec<UiNode> {
        let may = match &self.about {
            Ok(About::App(_, may)) => may,
            Ok(About::Theme(..) | About::Space { .. } | About::Skill(_)) => {
                return vec![dim(tr("This is no app any more"))];
            }
            Err(problem) => return vec![text(visible(problem), TextStyle::Error)],
        };
        let more = more_than_before(may, &app.asks, &drawer.system.services);
        let take = if more.is_empty() { tr("Update") } else { tr("Update and allow this") };
        let subject = self.into();
        let findings = drawer.findings(&subject);
        let kind = if findings.is_some() { ButtonKind::Normal } else { ButtonKind::Primary };
        let mut parts = vec![row(vec![
            UiNode::button("update", take, kind),
            button("skip", tr("Skip this version"), true),
        ])];
        parts.extend(findings);
        if !more.is_empty() {
            // Not a table: it would cut off the end of a long name of a website.
            let things = more.into_iter().map(|(line, until_now)| {
                let until_now = tr_with("Until now: {what}", &[("what", &until_now)]);
                let picture =
                    UiNode::Icon { id: "thing".into(), name: line.icon, label: String::new() };
                let words =
                    vec![text(line.what, TextStyle::Strong), dim(line.limit), dim(until_now)];
                row(vec![picture, spaced(2, words)])
            });
            parts.push(UiNode::Group {
                label: tr("It wants more than before").into(),
                children: things.collect(),
            });
        }
        if app.installed.as_ref().is_some_and(|it| it.is_changed) {
            let lost =
                tr("You changed this app here. The new version takes the place of your changes.");
            parts.push(text(lost, TextStyle::Strong));
        }
        if !self.package.news.is_empty() {
            let news = text(visible(&self.package.news), TextStyle::Normal);
            parts.push(titled(tr("What the author says"), vec![news]));
        }
        parts.push(dim(tr("Its data stay. Undo brings the old version back.")));
        parts.push(drawer.who_looked(&self.package.version, Some(&self.source), &subject, None));
        parts.extend(drawer.agent_says(&subject));
        parts
    }
}

/// Such as `1.4 → 1.5`. A stranger wrote both.
fn versions(item: &Item) -> String {
    let (now, new) = match item {
        Item::App(app) => (app.installed.as_ref().map(|it| it.version.as_str()), &app.update),
        Item::Skill(skill) => (Some(skill.version.as_str()), &skill.update),
        Item::Window(_) => return String::new(),
    };
    format!("{} → {}", visible(now.unwrap_or_default()), visible(new))
}

/// Each new thing with its limit, and what it was until now.
fn more_than_before(new: &May, old: &May, services: &[ServiceInfo]) -> Vec<(Permission, String)> {
    if new.is_in(old) {
        return Vec::new();
    }
    let before = permissions(old, services);
    let is_new = |line: &Permission| {
        !before.iter().any(|it| it.words == line.words && it.limit == line.limit)
    };
    let until_now = |line: &Permission| {
        let is_same = |it: &&Permission| it.words.iter().any(|word| line.words.contains(word));
        match before.iter().find(is_same) {
            Some(it) if it.what == line.what => it.limit.clone(),
            Some(it) => format!("{}, {}", it.what, it.limit),
            None => tr("not at all").into(),
        }
    };
    let lines = permissions(new, services).into_iter().filter(is_new);
    lines.map(|line| (until_now(&line), line)).map(|(before, line)| (line, before)).collect()
}
