//! The shelf Skills: what the agent knows how to do, the selected skill with everything about it, and the messages of
//! the shelf. How a new one gets here is in `adding_skills`, its page before that in `skill_page`, and the text of one
//! in `skill_text`. See [`crate::skills`].

use os_core::skill::SKILL_FILE;
use os_core::ui::USE_SKILL;
use os_core::{
    Actor, ButtonKind, Command, IconName, MenuItem, Message, NearbySkill, PackageSource,
    SavedSkill, SkillFile, Source, TextStyle, Tone, UiNode, WidgetMenu, tr, tr_with,
};
use serde::Serialize;
use serde_json::{Value, json};

use super::Drawer;
use super::mine::{head, names_of, titled};
use super::page::MAX_VERSION;
use super::skill_text::{editor, file_view};
use crate::apps::widgets::{
    button, checkbox, column, count, dim, icon_list, row, scroll, send, shorten, spaced, split,
    text,
};
use crate::question::visible;

const MAX_FROM: usize = 16;

/// What the person does on this shelf.
#[derive(Default, Serialize)]
pub struct Skills {
    /// The id of the selected skill.
    pub chosen: Option<String>,
    pub page: Page,
    /// Where the person says a skill is.
    pub path: String,
    /// The skills that they could add from this computer. `None` until the OS has looked.
    pub nearby: Option<Vec<NearbySkill>>,
    /// Whose words are in all of this. The OS reads it too.
    pub foreign: Vec<Source>,
}

#[derive(Default, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Page {
    #[default]
    Mine,
    /// The ways to a new one.
    Adding,
    /// The folders with skills on this computer.
    Folders,
    /// One file, to read. Its text is `None` until the OS has read it.
    File { path: String, text: Option<String> },
    /// The instructions, to change.
    Editing { text: Option<String>, problem: String, change: Change },
}

/// What the person did to the text of a skill.
#[derive(Default, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Change {
    #[default]
    None,
    Unsaved,
    /// They want to leave, and SalmOS asks if the text can go.
    Leaving,
}

impl Drawer {
    /// Those of the person first, then the ones of SalmOS.
    pub fn skills(&self) -> Vec<&SavedSkill> {
        let words = self.model.words.trim().to_lowercase();
        let has_words = |skill: &&SavedSkill| {
            let texts = [&skill.title, &skill.id, &skill.head.about];
            texts.into_iter().any(|text| text.to_lowercase().contains(&words))
        };
        let mut skills: Vec<_> = self.system.skills.iter().filter(has_words).collect();
        skills.sort_by_key(|skill| skill.is_built_in);
        skills
    }

    pub fn chosen_skill(&self) -> Option<&SavedSkill> {
        // What the person writes belongs to one skill, whatever they look for in the meantime.
        if matches!(self.model.skills.page, Page::File { .. } | Page::Editing { .. }) {
            let chosen = self.model.skills.chosen.as_ref();
            return self.system.skills.iter().find(|skill| Some(&skill.id) == chosen);
        }
        let shown = self.skills();
        let is_chosen = |skill: &&&SavedSkill| Some(&skill.id) == self.model.skills.chosen.as_ref();
        shown.iter().find(is_chosen).or(shown.first()).copied()
    }

    /// The messages of this shelf. `None` for any other one.
    pub fn use_skills(&mut self, msg: &Message) -> Option<Vec<Command>> {
        let is_person = msg.actor.is_owner();
        let arg = || msg.text("arg").or(msg.text("value")).unwrap_or_default().to_string();
        let checked = msg.payload["checked"] == true;
        Some(match msg.msg_type.as_str() {
            "pick_skill" => {
                let picked = msg.index("index").and_then(|index| self.skills().get(index).copied());
                self.model.skills.chosen = picked.map(|skill| skill.id.clone());
                self.model.skills.page = Page::Mine;
                Vec::new()
            }
            "skill_on" => self.about_skill("os.switch_skill", json!({ "checked": checked })),
            "trust_skill" if is_person => {
                self.about_skill("os.trust_skill", json!({ "checked": checked }))
            }
            "remove_skill" => {
                if let Some(title) = self.chosen_skill().map(|skill| skill.title.clone()) {
                    self.model.news =
                        tr_with("Removed {title}. Undo brings it back", &[("title", &title)]);
                }
                self.about_skill("os.remove_skill", json!({}))
            }
            "export_skill" => {
                if let Some(id) = self.chosen_skill().map(|skill| skill.id.clone()) {
                    self.model.news = tr_with(
                        "Its files are in skills/{name}. Others can add that folder",
                        &[("name", &id)],
                    );
                }
                self.about_skill("os.export_skill", json!({}))
            }
            "skill_file" => {
                let skill = self.chosen_skill()?;
                let file = skill.files.get(msg.index("index")?)?.path.clone();
                self.read_file_of_skill(file.clone(), Page::File { path: file, text: None })
            }
            "edit_skill" if is_person => {
                let (problem, change) = (String::new(), Change::None);
                let page = Page::Editing { text: None, problem, change };
                self.read_file_of_skill(SKILL_FILE.into(), page)
            }
            "skill_text" => {
                if let Page::Editing { text, change, .. } = &mut self.model.skills.page {
                    (*text, *change) = (Some(arg()), Change::Unsaved);
                }
                Vec::new()
            }
            "throw_away" => {
                self.model.skills.page = Page::Mine;
                Vec::new()
            }
            "keep_skill" if is_person => self.keep_text(),
            "skill_read" if msg.actor == Actor::System => {
                self.take_text(msg);
                Vec::new()
            }
            _ => return self.add_skills(msg),
        })
    }

    /// A message to the OS about the selected skill.
    pub(super) fn about_skill(&self, msg_type: &str, mut payload: Value) -> Vec<Command> {
        let Some(skill) = self.chosen_skill() else { return Vec::new() };
        payload["skill"] = json!(skill.id);
        vec![send(msg_type, payload)]
    }

    pub fn skills_view(&self) -> UiNode {
        let has_own = self.system.skills.iter().any(|skill| !skill.is_built_in);
        match (&self.model.skills.page, self.chosen_skill()) {
            (Page::Folders, _) => self.folders_view(),
            (Page::Adding, _) => self.adding_view(true),
            _ if !has_own => self.adding_view(false),
            (_, None) => {
                scroll("mine", vec![self.skills_head(), dim(tr("No skill has this name"))])
            }
            (Page::File { path, text }, Some(skill)) => file_view(skill, path, text.as_deref()),
            (Page::Editing { text, problem, change }, Some(skill)) => {
                editor(skill, text.as_deref(), problem, *change)
            }
            (Page::Mine, Some(skill)) => {
                let mut mine = vec![self.skills_head(), self.skill_list(skill)];
                mine.extend(self.nearby_rows(true));
                split(0.44, scroll("mine", mine), about(skill, self.has_market()))
            }
        }
    }

    fn skills_head(&self) -> UiNode {
        let mut add = button("add_skill", tr("Add a skill"), true);
        if let UiNode::Button { icon, .. } = &mut add {
            *icon = Some(IconName::Plus);
        }
        row(vec![text(tr("Skills"), TextStyle::Heading), add])
    }

    fn skill_list(&self, selected: &SavedSkill) -> UiNode {
        let skills = self.skills();
        let index = skills.iter().position(|skill| skill.id == selected.id);
        let rows = skills.iter().map(|skill| (IconName::Skill, skill.title.clone()));
        let mut list = icon_list("pick_skill", rows, index);
        if let UiNode::List { notes, tones, .. } = &mut list {
            *notes = skills.iter().map(|skill| in_short(skill)).collect();
            let is_broken = |skill: &&SavedSkill| skill.problem.is_some();
            let tone = |skill| if is_broken(skill) { Tone::Bad } else { Tone::Neutral };
            *tones = skills.iter().map(tone).collect();
        }
        column(vec![list])
    }

    pub fn skills_status(&self) -> String {
        match &self.model.skills.page {
            Page::Adding | Page::Folders => tr("Nothing is added before you say so").into(),
            Page::Editing { .. } => tr("Your agent reads this when it uses the skill").into(),
            Page::Mine | Page::File { .. } => {
                let number = count(self.system.skills.len(), tr("1 skill"), tr("{count} skills"));
                let hint = tr("Without the check mark, a skill waits until you write its name");
                let has_own = self.system.skills.iter().any(|skill| !skill.is_built_in);
                if has_own { format!("{number}. {hint}") } else { number }
            }
        }
    }

    pub fn skill_menu(&self) -> Option<WidgetMenu> {
        self.chosen_skill().filter(|skill| !skill.is_built_in)?;
        let items = vec![
            MenuItem::new("edit_skill", tr("Edit"), IconName::Pencil),
            MenuItem::new("export_skill", tr("Share it"), IconName::Share),
            MenuItem::line(),
            MenuItem::new("remove_skill", tr("Remove"), IconName::Trash).keys("delete backspace"),
        ];
        Some(WidgetMenu::new("pick_skill", items))
    }
}

/// Whose it is, or what is wrong with it.
pub fn in_short(skill: &SavedSkill) -> String {
    if skill.problem.is_some() {
        return tr("doesn't work").into();
    }
    if !skill.is_on {
        return tr("only by hand").into();
    }
    if skill.is_built_in {
        return "SalmOS".into();
    }
    let from = match &skill.source {
        None if skill.foreign.is_empty() => tr("yours").into(),
        None => names_of(&skill.foreign),
        Some(PackageSource::Repo { repo, .. }) => {
            repo.split('/').next().unwrap_or_default().to_string()
        }
        Some(PackageSource::File { .. }) => tr("from a folder").into(),
        Some(source) => source.to_string(),
    };
    shorten(&visible(&from), MAX_FROM)
}

/// Such as `from github.com/marta/skills · version 1.2`, or `yours · /weekly-report`.
fn origin(skill: &SavedSkill) -> String {
    let mut words = vec![match &skill.source {
        _ if skill.is_built_in => tr_with("from {source}", &[("source", &"SalmOS")]),
        None if skill.foreign.is_empty() => tr("yours").into(),
        None => tr_with("from {source}", &[("source", &names_of(&skill.foreign))]),
        Some(source) => tr_with("from {source}", &[("source", &names_of(&[source.mark()]))]),
    }];
    if skill.source.is_some() && !skill.version.is_empty() {
        let number = shorten(&visible(&skill.version), MAX_VERSION);
        words.push(tr_with("version {number}", &[("number", &number)]));
    }
    if words.len() == 1 && skill.foreign.is_empty() {
        words.push(format!("/{}", skill.id));
    }
    words.join(" · ")
}

/// The selected skill and what can be done with it.
fn about(skill: &SavedSkill, has_market: bool) -> UiNode {
    let mut parts = vec![head(IconName::Skill, &skill.title, vec![dim(origin(skill))])];
    let mut buttons = Vec::new();
    if skill.problem.is_none() {
        let id = format!("{USE_SKILL}{}", skill.id);
        buttons.push(UiNode::button(&id, tr("Use it"), ButtonKind::Primary));
    } else {
        buttons.push(UiNode::button("edit_skill", tr("Repair it"), ButtonKind::Primary));
    }
    if !skill.is_built_in {
        let edit = if skill.source.is_some() {
            tr("Edit. It gets no more updates then")
        } else {
            tr("Edit")
        };
        if skill.problem.is_none() {
            buttons.push(UiNode::icon_button("edit_skill", IconName::Pencil, edit, true));
        }
        buttons.push(UiNode::icon_button("export_skill", IconName::Share, tr("Share it"), true));
        // Whose repository it is, the server finds out.
        let is_repo = matches!(skill.source, Some(PackageSource::Repo { .. }));
        if has_market && skill.problem.is_none() && (is_repo || skill.foreign.is_empty()) {
            buttons.push(UiNode::icon_button("publish", IconName::Store, tr("Publish…"), true));
        }
        buttons.push(UiNode::icon_button("remove_skill", IconName::Trash, tr("Remove"), true));
    }
    parts.push(row(buttons));
    if let Some(problem) = &skill.problem {
        let children = vec![text(visible(problem), TextStyle::Normal)];
        parts.push(UiNode::Group { label: tr("It can't be used yet").into(), children });
    } else {
        parts.push(text(visible(&skill.head.about), TextStyle::Normal));
        let by_hand = tr_with("Without this, only when you write /{name}.", &[("name", &skill.id)]);
        let is_on = checkbox("skill_on", tr("Your agent uses it when it fits"), skill.is_on);
        parts.push(spaced(4, vec![is_on, dim(by_hand)]));
    }
    if skill.problem.is_none() && (skill.is_trusted || !skill.foreign.is_empty()) {
        let label = tr("I have read it, and it counts like my own words");
        parts.push(spaced(
            4,
            vec![
                checkbox("trust_skill", label, skill.is_trusted),
                dim(tr(
                    "Without this, your agent asks you before it changes something with this skill. An update takes it back.",
                )),
            ],
        ));
    }
    if !skill.files.is_empty() {
        parts.push(titled(tr("What is in it"), vec![files_of(&skill.files)]));
    }
    scroll("about", parts)
}

fn files_of(files: &[SkillFile]) -> UiNode {
    let icon = |file: &SkillFile| match file.path.as_str() {
        SKILL_FILE => IconName::Notes,
        _ if file.is_script => IconName::Terminal,
        _ => IconName::File,
    };
    let rows = files.iter().map(|file| (icon(file), visible(&file.path)));
    let mut list = icon_list("skill_file", rows, None);
    if let UiNode::List { notes, .. } = &mut list {
        *notes = files.iter().map(size).collect();
    }
    column(vec![list])
}

fn size(file: &SkillFile) -> String {
    match file.lines {
        _ if file.is_script => tr("a script").into(),
        0 => tr("not a text").into(),
        lines => count(lines, tr("1 line"), tr("{count} lines")),
    }
}

pub fn back() -> UiNode {
    UiNode::icon_button("back", IconName::Back, tr("Back"), true)
}
