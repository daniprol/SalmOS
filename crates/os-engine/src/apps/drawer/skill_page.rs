//! The page of a skill from somebody else. A skill is nothing but words for the agent, so the person can read all of
//! them here before they get it.

use os_core::skill::{SkillHead, about_parts};
use os_core::{
    ButtonKind, Command, IconName, PackageSource, PackedFile, SavedSkill, TextStyle, UiNode, tr,
    tr_with,
};
use serde_json::json;

use super::Drawer;
use super::choosing::Shelf;
use super::importing::{About, Candidate, Importing};
use super::mine::{names_of, titled};
use super::page::MAX_VERSION;
use super::skills::{Page, back};
use crate::apps::widgets::{
    button, count, dim, noted_list, row, scroll, send, shorten, shorten_middle, spaced, text,
};
use crate::question::visible;

/// How much of the instructions shows at first.
const FIRST_LINES: usize = 8;
const FIRST_LETTERS: usize = 700;
/// The longest words at the right end of a row.
const MAX_NOTE: usize = 22;

impl Candidate {
    pub fn skill_view(&self, head: &SkillHead, page: &Importing, drawer: &Drawer) -> UiNode {
        let old = drawer.skill_in_place(self);
        let is_same = old.is_some_and(|old| is_from(old, &self.source));
        // Nobody counts versions in their own folder, so it can always be newer.
        let is_folder = matches!(self.source, PackageSource::File { .. });
        let is_here =
            is_same && !is_folder && old.is_some_and(|old| old.version == self.package.version);
        let subject = self.into();
        let findings = drawer.findings(&subject);
        let label = match self.source {
            _ if is_here => tr("Get it again"),
            _ if is_same => tr("Update"),
            _ if is_folder => tr("Add it"),
            _ => tr("Get it"),
        };
        let kind =
            if findings.is_some() || is_here { ButtonKind::Normal } else { ButtonKind::Primary };
        let picture =
            UiNode::Icon { id: "picture".into(), name: IconName::Skill, label: String::new() };
        let names = vec![
            text(self.package.name.clone(), TextStyle::Heading),
            text(visible(about_parts(&head.about).0), TextStyle::Normal),
            dim(self.subtitle(&names_of(&page.foreign))),
        ];
        let get = UiNode::button("get", label, kind);
        let mut parts = vec![row(vec![back(), picture, spaced(2, names), get])];
        if let Some(old) = old.filter(|old| !is_same || !is_here && !old.version.is_empty()) {
            parts.push(dim(if is_same {
                let number = shorten(&visible(&old.version), MAX_VERSION);
                tr_with(
                    "It takes the place of version {number}, which you have.",
                    &[("number", &number)],
                )
            } else {
                tr("You have another skill with this name. It takes the place of that one.").into()
            }));
        }
        parts.extend(findings);
        let right = match &self.source {
            PackageSource::File { .. } => good_to_know(head),
            source => {
                let check = drawer.check_link(self);
                drawer.who_looked(&self.package.version, Some(source), &subject, check)
            }
        };
        let children = vec![self.what_is_in_it(head), right];
        parts.push(UiNode::Grid { cols: 2, least: None, gap: Some(24), children });
        parts.extend(drawer.agent_says(&subject));
        parts.push(self.its_text(head, page.shows_code));
        if page.shows_code {
            parts.extend(self.other_texts());
        }
        scroll("app", parts)
    }

    /// Everything about a new version but what is different in it.
    pub fn as_new_skill(&self, drawer: &Drawer) -> Vec<UiNode> {
        if let Err(problem) = &self.about {
            return vec![text(visible(problem), TextStyle::Error)];
        }
        let subject = self.into();
        let findings = drawer.findings(&subject);
        let kind = if findings.is_some() { ButtonKind::Normal } else { ButtonKind::Primary };
        let mut parts = vec![row(vec![
            UiNode::button("update", tr("Update"), kind),
            button("skip", tr("Skip this version"), true),
        ])];
        parts.extend(findings);
        if !self.package.news.is_empty() {
            let news = text(visible(&self.package.news), TextStyle::Normal);
            parts.push(titled(tr("What the author says"), vec![news]));
        }
        parts.push(dim(tr(
            "If you said that you trust it, that ends. Undo brings the old version back.",
        )));
        parts.push(drawer.who_looked(&self.package.version, Some(&self.source), &subject, None));
        parts.extend(drawer.agent_says(&subject));
        parts
    }

    /// Such as `Skill · Version 1.2 · github.com/marta/skills/meeting-notes`.
    fn subtitle(&self, from: &str) -> String {
        let number = shorten(&visible(&self.package.version), MAX_VERSION);
        let version =
            (!number.is_empty()).then(|| tr_with("Version {number}", &[("number", &number)]));
        let from = Some(tr_with("from {source}", &[("source", &from)]));
        let parts = [Some(tr("Skill").to_string()), version, from];
        parts.into_iter().flatten().collect::<Vec<_>>().join(" · ")
    }

    fn what_is_in_it(&self, head: &SkillHead) -> UiNode {
        let files = self.package.skill_files();
        let scripts: Vec<_> = files.iter().filter(|file| file.is_script).collect();
        let others = files.len() - scripts.len() - 1;
        let number = |count: usize| if count == 0 { tr("none").into() } else { count.to_string() };
        let lines = count(self.instructions().lines().count(), tr("1 line"), tr("{count} lines"));
        let script = match scripts[..] {
            [one] => shorten_middle(&visible(&one.path), MAX_NOTE),
            _ => number(scripts.len()),
        };
        let rows = [
            (IconName::Notes, tr("Instructions").into(), lines),
            (IconName::File, tr("Other files").into(), number(others)),
            (IconName::Terminal, tr("Scripts").into(), script),
        ];
        let mut parts = vec![noted_list(rows)];
        if !scripts.is_empty() {
            parts.push(dim(tr("Your agent asks you before it runs a script")));
        }
        if head.needs.chars().count() > MAX_NOTE {
            let needs = visible(&head.needs);
            parts.push(dim(tr_with("It needs: {what}", &[("what", &needs)])));
        }
        titled(tr("What is in it"), parts)
    }

    fn instructions(&self) -> &str {
        SkillHead::read(&self.code).map(|(_, text)| text).unwrap_or_default()
    }

    /// What the agent would read, the beginning or all of it. It sees the description with every request.
    fn its_text(&self, head: &SkillHead, shows_all: bool) -> UiNode {
        let all = self.instructions();
        let lines: Vec<&str> = all.lines().collect();
        let mut first = lines.iter().take(FIRST_LINES).copied().collect::<Vec<_>>().join("\n");
        if first.chars().count() > FIRST_LETTERS {
            first = shorten(&first, FIRST_LETTERS);
        }
        let has_more = first != lines.join("\n") || self.package.files.len() > 1;
        let shown = if shows_all { all } else { &first };
        let when = visible(about_parts(&head.about).1);
        let mut children: Vec<UiNode> =
            (!when.is_empty()).then(|| text(when, TextStyle::Strong)).into_iter().collect();
        children.push(text(visible(shown), TextStyle::Normal));
        if has_more {
            let label = if shows_all {
                tr("Show less").into()
            } else if self.package.files.len() > 1 {
                tr("All of it, with the other files").into()
            } else {
                tr_with("All {count} lines", &[("count", &lines.len())])
            };
            children.push(UiNode::Link { id: "code".into(), label, style: TextStyle::Normal });
        }
        let group = UiNode::Group { label: String::new(), children };
        titled(tr("What it tells your agent"), vec![group])
    }

    fn other_texts(&self) -> impl Iterator<Item = UiNode> {
        let others = self.package.files.iter().filter(|(path, _)| **path != self.package.entry);
        others.map(|(path, file)| {
            let words = match file {
                PackedFile::Text(words) => text(visible(words), TextStyle::Mono),
                PackedFile::Bytes { .. } => dim(tr("not a text")),
            };
            titled(&visible(path), vec![words])
        })
    }
}

/// About a folder of this computer, which nobody else looked at.
fn good_to_know(head: &SkillHead) -> UiNode {
    let or = |words: &str, other: &str| {
        let words = visible(words);
        if words.is_empty() { other.to_string() } else { shorten(&words, MAX_NOTE) }
    };
    let rows = [
        (IconName::Info, tr("It needs").into(), or(&head.needs, tr("nothing else"))),
        (IconName::Copy, tr("It is copied").into(), tr("the folder stays").into()),
        (IconName::Person, tr("Written by").into(), or(&head.author, tr("not said"))),
    ];
    titled(tr("Good to know"), vec![noted_list(rows)])
}

fn is_from(old: &SavedSkill, source: &PackageSource) -> bool {
    old.source.as_ref().is_some_and(|it| it.is_same_app(source) || it == source)
}

impl Drawer {
    /// The skill of the person that has the same name.
    pub fn skill_in_place(&self, new: &Candidate) -> Option<&SavedSkill> {
        self.system.skills.iter().find(|old| !old.is_built_in && old.id == new.package.id)
    }

    /// The person gets the skill on the screen. `None` when there is none.
    pub fn get_skill(&mut self) -> Option<Vec<Command>> {
        let new = self.model.importing.as_ref()?.app.as_ref()?;
        let Ok(About::Skill(_)) = &new.about else { return None };
        let mut payload = new.payload();
        // The page said so.
        payload["replace"] = json!(self.skill_in_place(new).is_some());
        self.model.skills.chosen = Some(new.package.id.clone());
        let count = self.count_use();
        self.model.skills.page = Page::Mine;
        (self.model.importing, self.model.shelf) = (None, Some(Shelf::Skills));
        self.model.words.clear();
        Some([send("os.add_skill", payload)].into_iter().chain(count).collect())
    }
}
