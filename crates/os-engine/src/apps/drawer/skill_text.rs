//! The text of a skill that the person has: to read one of its files, and to change the instructions.

use os_core::skill::SkillHead;
use os_core::{ButtonKind, Command, Message, SavedSkill, TextStyle, UiNode, tr, tr_with};
use serde_json::json;

use super::Drawer;
use super::skills::{Change, Page, Skills, back};
use crate::apps::widgets::{button, column, dim, row, scroll, spaced, text};
use crate::question::visible;

const LEAST_ROWS: u16 = 6;

impl Drawer {
    pub(super) fn read_file_of_skill(&mut self, file: String, page: Page) -> Vec<Command> {
        let Some(skill) = self.chosen_skill().map(|skill| skill.id.clone()) else {
            return Vec::new();
        };
        (self.model.skills.chosen, self.model.skills.page) = (Some(skill.clone()), page);
        vec![Command::ReadSkill { skill, file }]
    }

    pub(super) fn take_text(&mut self, msg: &Message) {
        let Skills { chosen, page, .. } = &mut self.model.skills;
        let new = msg.text("text").map(String::from);
        let is_it = chosen.as_deref() == msg.text("skill");
        match page {
            Page::File { path, text } if is_it && Some(&**path) == msg.text("file") => *text = new,
            Page::Editing { text, .. } if is_it && text.is_none() => *text = new,
            _ => {}
        }
    }

    /// Only a text that still says what the skill is for can take the place of the old one.
    pub(super) fn keep_text(&mut self) -> Vec<Command> {
        let Page::Editing { text: Some(text), problem, .. } = &mut self.model.skills.page else {
            return Vec::new();
        };
        if let Err(error) = SkillHead::read(text) {
            *problem = error.reason();
            return Vec::new();
        }
        let text = std::mem::take(text);
        let write = self.about_skill("os.write_skill", json!({ "text": text }));
        self.model.skills.page = Page::Mine;
        write
    }
}

/// One file of a skill, to read.
pub fn file_view(skill: &SavedSkill, path: &str, words: Option<&str>) -> UiNode {
    let names = vec![text(visible(path), TextStyle::Heading), dim(skill.title.clone())];
    let words = words.map_or_else(
        || dim(tr("Reading…")),
        |words| {
            let is_text = path.ends_with(".md");
            text(visible(words), if is_text { TextStyle::Normal } else { TextStyle::Mono })
        },
    );
    scroll("file", vec![row(vec![back(), spaced(2, names)]), words])
}

/// The instructions, to change. The field takes all of the height, so that only the text scrolls.
pub fn editor(skill: &SavedSkill, words: Option<&str>, problem: &str, change: Change) -> UiNode {
    let title = tr_with("Edit {title}", &[("title", &skill.title)]);
    let hint =
        tr("The description at the top is all that your agent sees before it uses the skill");
    let names = vec![text(title, TextStyle::Heading), dim(hint)];
    let keep = UiNode::button("keep_skill", tr("Save"), ButtonKind::Primary);
    // Without a list around it, nothing keeps the page away from the upper edge.
    let mut parts = vec![row(Vec::new()), row(vec![back(), spaced(2, names), keep])];
    if change == Change::Leaving {
        let ask = text(tr("Throw away what you wrote?"), TextStyle::Strong);
        parts.push(row(vec![ask, button("throw_away", tr("Throw away"), true)]));
    }
    if !problem.is_empty() {
        parts.push(text(visible(problem), TextStyle::Error));
    }
    parts.push(match words {
        None => dim(tr("Reading…")),
        Some(words) => {
            let mut editor = UiNode::input("skill_text", words, "");
            if let UiNode::Input { rows, .. } = &mut editor {
                *rows = LEAST_ROWS;
            }
            editor
        }
    });
    column(parts)
}
