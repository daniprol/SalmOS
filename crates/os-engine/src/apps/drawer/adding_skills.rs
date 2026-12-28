//! The ways to a new skill: the agent writes one, somebody shares one, or it is in a folder of this computer.

use os_core::skill::skill_id;
use os_core::ui::USE_SKILL;
use os_core::{
    Actor, ButtonKind, Command, IconName, Message, NearbySkill, Source, TextStyle, UiNode, tr,
    tr_with,
};

use super::Drawer;
use super::choosing::Shelf;
use super::mine::titled;
use super::skills::{Change, Page, back, in_short};
use crate::apps::widgets::{
    button, column, count, dim, icon_list, input, noted_list, row, scroll, spaced, text,
};
use crate::question::visible;
use crate::skills::is_outside;

/// The skill that writes skills.
const MAKE: &str = "make-a-skill";
/// How many names stand on one line.
const MAX_NAMES: usize = 4;

impl Drawer {
    /// What the shelf needs from the OS. It only looks at the names, and only while the shelf is open.
    pub fn open_skills(&mut self) -> Vec<Command> {
        // A text that is not saved stays there.
        if !matches!(&self.model.skills.page, Page::Editing { change, .. } if *change != Change::None)
        {
            self.model.skills.page = Page::Mine;
        }
        vec![Command::FindSkills]
    }

    pub(super) fn add_skills(&mut self, msg: &Message) -> Option<Vec<Command>> {
        let is_person = msg.actor.is_owner();
        let is_here = self.model.importing.is_none() && self.shelf() == Shelf::Skills;
        let skills = &mut self.model.skills;
        match msg.msg_type.as_str() {
            "add_skill" => {
                skills.page = Page::Adding;
                return Some(vec![Command::FindSkills]);
            }
            "skill_folder" => skills.page = Page::Folders,
            "skill_path" => {
                skills.path = msg.text("value").unwrap_or_default().into();
                if msg.payload.get("submit").is_some() && is_person {
                    let path = skills.path.trim().to_string();
                    return Some(self.model.look_at_folder(&path));
                }
            }
            "look_at_skill" if is_person => {
                return Some(self.model.look_at_folder(msg.text("arg").unwrap_or_default()));
            }
            "nearby" if is_person => {
                let path = self.nearby().nth(msg.index("index")?)?.path.clone();
                return Some(self.model.look_at_folder(&path));
            }
            "skills_found" if msg.actor == Actor::System => {
                skills.nearby = serde_json::from_value(msg.payload["skills"].clone()).ok();
                let others = skills.nearby.iter().flatten().filter(|it| is_outside(&it.path));
                let foreign = others.take(1).map(|it| Source::File { path: it.path.clone() });
                skills.foreign = foreign.collect();
            }
            "back" if is_here => match &mut skills.page {
                Page::Editing { change, .. } if *change != Change::None => {
                    *change = Change::Leaving;
                }
                Page::Folders => skills.page = Page::Adding,
                page => *page = Page::Mine,
            },
            _ => return None,
        }
        Some(Vec::new())
    }

    /// The skills on this computer that the person doesn't have yet.
    fn nearby(&self) -> impl Iterator<Item = &NearbySkill> {
        let is_new = |found: &&NearbySkill| {
            let id = skill_id(&found.name);
            self.system.skills.iter().all(|skill| skill.id != id)
        };
        self.model.skills.nearby.iter().flatten().filter(is_new)
    }

    /// The page behind "Add a skill". For somebody without any, it is the whole shelf.
    pub fn adding_view(&self, has_back: bool) -> UiNode {
        let about = tr(
            "A skill tells your agent how you want something done, so that you explain it only once",
        );
        let title = if has_back { tr("Add a skill") } else { tr("Skills") };
        let names = spaced(2, vec![text(title, TextStyle::Heading), dim(about)]);
        let head = if has_back { row(vec![back(), names]) } else { names };
        let write =
            UiNode::button(&format!("{USE_SKILL}{MAKE}"), tr("Write one"), ButtonKind::Primary);
        let mut ways = vec![way(
            IconName::Agent,
            tr("Let the agent write it"),
            tr("Say what you do again and again. It asks what it needs to know."),
            write,
        )];
        ways.push(way(
            IconName::Folder,
            tr("Add a folder"),
            tr("Skills that you have for other agents work here too: a folder with SKILL.md."),
            button("skill_folder", tr("Choose it"), true),
        ));
        if self.has_market() {
            ways.push(way(
                IconName::Store,
                tr("Get one from Agora"),
                tr("Skills that other people use, with all of their text to read first."),
                button("skills_in_agora", tr("Look around"), true),
            ));
        }
        let cols = ways.len() as u16;
        let mut parts =
            vec![head, UiNode::Grid { cols, gap: Some(16), children: ways, least: Some(220) }];
        parts.extend(self.nearby_rows(false));
        if !has_back {
            let rows = self.skills().into_iter();
            let rows = rows.map(|skill| (IconName::Skill, skill.title.clone(), in_short(skill)));
            parts.push(titled(tr("Skills that you have"), vec![noted_list(rows)]));
        }
        let command = text("salmos skill add ~/skills/weekly-report", TextStyle::Mono);
        parts.push(UiNode::Flow { children: vec![dim(tr("In the terminal:")), dim(" "), command] });
        scroll("adding", parts)
    }

    /// The skills that are on this computer and not here: first what the agent wrote for the person,
    /// and nothing else if `only_own`.
    pub fn nearby_rows(&self, only_own: bool) -> Vec<UiNode> {
        let (others, own): (Vec<_>, Vec<_>) = self.nearby().partition(|it| is_outside(&it.path));
        let row_of = |found: &[&NearbySkill], title: String| {
            let folder = found.first()?.path.rsplit_once(['/', '\\'])?.0;
            let names: Vec<String> = found.iter().take(MAX_NAMES).map(|it| title_of(it)).collect();
            let more = if found.len() > MAX_NAMES { "…" } else { "" };
            let names = format!("{}{more}", names.join(", "));
            let line =
                tr_with("In {folder}: {names}", &[("folder", &visible(folder)), ("names", &names)]);
            let look = match found {
                [one] => button(&format!("look_at_skill:{}", one.path), tr("Look at it"), true),
                _ => button("skill_folder", tr("Look at them"), true),
            };
            let words = spaced(2, vec![text(title, TextStyle::Strong), dim(line)]);
            Some(UiNode::Group { label: String::new(), children: vec![row(vec![words, look])] })
        };
        let own_title = count(
            own.len(),
            tr("A new skill is in your SalmOS folder"),
            tr("{count} new skills are in your SalmOS folder"),
        );
        let title = count(
            others.len(),
            tr("1 skill of another agent is on this computer"),
            tr("{count} skills of another agent are on this computer"),
        );
        let others = if only_own { None } else { row_of(&others, title) };
        row_of(&own, own_title).into_iter().chain(others).collect()
    }

    /// The person says where the folder is, or chooses one that SalmOS found.
    pub fn folders_view(&self) -> UiNode {
        let about =
            tr("It is copied, and the folder stays as it is. You read it before you add it");
        let names = vec![text(tr("Add a folder"), TextStyle::Heading), dim(about)];
        let path = input(
            "skill_path",
            &self.model.skills.path,
            tr("Its path, such as ~/skills/weekly-report, and Enter"),
        );
        let hint = dim(tr("A .zip or .skill file works too."));
        let mut parts = vec![row(vec![back(), spaced(2, names)]), spaced(4, vec![path, hint])];
        let nearby: Vec<&NearbySkill> = self.nearby().collect();
        if !nearby.is_empty() {
            let rows = nearby.iter().map(|it| (IconName::Skill, title_of(it)));
            let mut list = icon_list("nearby", rows, None);
            if let UiNode::List { notes, .. } = &mut list {
                *notes = nearby.iter().map(|it| visible(&it.path)).collect();
            }
            parts.push(titled(tr("On this computer"), vec![column(vec![list])]));
        }
        scroll("folders", parts)
    }
}

fn title_of(found: &NearbySkill) -> String {
    visible(&os_core::skill::title_of(&found.name))
}

/// One way to a skill, as a card.
fn way(icon: IconName, title: &str, about: &str, action: UiNode) -> UiNode {
    let picture = UiNode::Icon { id: format!("picture:{title}"), name: icon, label: String::new() };
    let children = vec![
        row(vec![picture, text(title, TextStyle::Strong)]),
        text(about, TextStyle::Normal),
        row(vec![action]),
    ];
    UiNode::Group { label: String::new(), children }
}
