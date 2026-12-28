//! How an agent uses skills. Each request has their names with one line about them, and the tool `use_skill` reads the
//! rest when it is needed, so that a hundred skills cost no more than a few.
//!
//! A person can also begin a request with the name, such as `/weekly-report for May`. Then the skill is read before the
//! agent thinks for the first time.

use os_core::skill::{SKILL_FILE, SkillHead};
use os_core::{SavedSkill, Source, ToolCall};
use serde_json::{Value, json};

use crate::harness::AgentPrompt;
use crate::runtime::Runtime;

/// How long the lines about all skills are together, and about one of them, in letters.
const ALL_LINES: usize = 12_000;
const LINE: (usize, usize) = (80, 400);
/// How much of a text the agent gets at once, in bytes. A usual skill has less.
const PART: usize = 18_000;

impl Runtime {
    /// Those that an agent can use now.
    fn usable_skills(&self) -> impl Iterator<Item = &SavedSkill> {
        self.skill_shelf
            .skills()
            .filter(|skill| skill.problem.is_none() && self.is_skill_on(&skill.id))
    }

    /// One line for each skill. With many of them, the lines are shorter.
    pub(crate) fn skills_in_words(&self) -> Vec<String> {
        let count = self.usable_skills().count().max(1);
        let most = (ALL_LINES / count).clamp(LINE.0, LINE.1);
        let line = |skill: &SavedSkill| {
            let about: String = skill.head.about.chars().take(most).collect();
            format!("{}: {about}", skill.id)
        };
        self.usable_skills().map(line).collect()
    }

    /// The tool `use_skill`.
    pub(crate) fn use_skill(
        &self,
        name: &str,
        file: Option<&str>,
        part: Option<usize>,
    ) -> Result<Value, String> {
        let name = name.trim().trim_start_matches('/');
        let Some(skill) = self.usable_skills().find(|skill| skill.id == name) else {
            let known: Vec<&str> = self.usable_skills().map(|skill| skill.id.as_str()).collect();
            let known = if known.is_empty() { "(none)".into() } else { known.join(", ") };
            return Err(format!("there is no skill `{name}`. The skills are: {known}"));
        };
        let file = file.map(|it| it.trim_start_matches("./")).filter(|it| !it.is_empty());
        let others: Vec<&str> =
            skill.files.iter().map(|it| it.path.as_str()).filter(|it| *it != SKILL_FILE).collect();
        let text = self
            .skill_shelf
            .text(name, file.unwrap_or(SKILL_FILE))
            .map_err(|error| format!("{error}. Its other files are: {}", others.join(", ")))?;
        let mut answer = json!({});
        let text = match file {
            Some(_) => text,
            None => {
                if !others.is_empty() {
                    answer["files"] = json!(others);
                }
                if skill.files.iter().any(|file| file.is_script) {
                    // `run_command` can read there, but not write.
                    answer["folder"] = json!(self.skill_shelf.folder().join(name));
                }
                SkillHead::read(&text).map(|(_, body)| body.into()).unwrap_or(text)
            }
        };
        let parts = parts_of(&text);
        let number = part.unwrap_or(1).clamp(1, parts.len());
        let field = if file.is_some() { "text" } else { "instructions" };
        answer[field] = json!(parts[number - 1]);
        if parts.len() > 1 {
            (answer["part"], answer["parts"]) = (json!(number), json!(parts.len()));
        }
        Ok(answer)
    }

    /// Whose words are in what [`Runtime::use_skill`] returned.
    pub(crate) fn foreign_in_skill(&self, name: &str) -> Vec<Source> {
        self.skill_shelf.foreign(name.trim().trim_start_matches('/'))
    }

    pub(crate) fn title_of_skill(&self, name: &str) -> String {
        self.skill_shelf.find(name).map_or_else(|| name.into(), |skill| skill.title.clone())
    }

    /// The skill that a request begins with, as the first call of its agent.
    pub(crate) fn skill_of(&self, prompt: &AgentPrompt) -> Option<ToolCall> {
        let name = prompt.prompt.trim_start().strip_prefix('/')?.split_whitespace().next()?;
        let skill = self.usable_skills().find(|skill| skill.id == name)?;
        Some(ToolCall::UseSkill { name: skill.id.clone(), file: None, part: None })
    }
}

/// A long text in pieces that end with a line where possible.
fn parts_of(text: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut rest = text;
    while rest.len() > PART {
        let most = rest.floor_char_boundary(PART);
        let end = rest[..most].rfind('\n').map_or(most, |end| end + 1);
        let (part, more) = rest.split_at(end);
        parts.push(part);
        rest = more;
    }
    parts.push(rest);
    parts
}
