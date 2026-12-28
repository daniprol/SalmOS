//! The lines at the top of `SKILL.md`, between two lines with `---`.
//!
//! They are YAML, but of the few kinds that people use there: a text on one line or on several, in quotes or not, and
//! one level of names below `metadata`. What is not understood is left out, because many skills were written for a
//! program that is less exact. Only a description must be there: without one, no agent knows when to use the skill.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::{MAX_NAME, skill_id};
use crate::error::OsError;
use crate::language::{tr, tr_with};

/// The longest description, as in the open format. A longer one is cut.
const MAX_ABOUT: usize = 1024;
const MARK: &str = "---";

/// What a skill says about itself.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SkillHead {
    pub name: String,
    /// What it does and when to use it, on one line.
    pub about: String,
    pub version: String,
    pub author: String,
    pub license: String,
    /// What it needs, in the words of its author, such as `Needs git and the network`.
    pub needs: String,
    /// The tools that its author would allow. SalmOS never does that because of a file, so this is only to read.
    pub tools: String,
}

impl SkillHead {
    /// Reads the text of a `SKILL.md`. Also returns the instructions, which are the rest of it.
    pub fn read(text: &str) -> Result<(SkillHead, &str), OsError> {
        let text = text.trim_start_matches('\u{feff}').trim_start();
        let Some((head, body)) = split(text) else {
            return Err(OsError::Invalid(
                tr("line 1: SKILL.md begins with a line ---, its name and description, and a line ---")
                    .into(),
            ));
        };
        // The first line with --- counts too.
        let last = head.lines().count() + 1;
        let mut fields = fields(head);
        let mut take =
            |names: &[&str]| names.iter().find_map(|name| fields.remove(*name)).unwrap_or_default();
        let head = SkillHead {
            name: one_line(&take(&["name"])),
            about: cut(&one_line(&take(&["description"])), MAX_ABOUT),
            version: one_line(&take(&["metadata.version", "version"])),
            author: one_line(&take(&["metadata.author", "author"])),
            license: one_line(&take(&["license"])),
            needs: one_line(&take(&["compatibility"])),
            tools: one_line(&take(&["allowed-tools"])),
        };
        if head.about.is_empty() {
            return Err(OsError::Invalid(tr_with(
                "lines 1 to {last}: a description is missing, so no agent would know when to use the skill",
                &[("last", &last)],
            )));
        }
        Ok((head, body))
    }

    /// What the open format doesn't allow, although SalmOS takes it. Another program can refuse such a skill.
    pub fn mistakes(&self, folder: &str) -> Vec<String> {
        let mut mistakes = Vec::new();
        if self.name.is_empty() {
            mistakes.push("it has no `name`".into());
        } else if self.name != skill_id(&self.name) {
            mistakes.push(format!(
                "`name` can only have a-z, 0-9 and single hyphens, and {MAX_NAME} letters at most"
            ));
        } else if self.name != folder {
            mistakes.push(format!("the folder should have the name of the skill, `{}`", self.name));
        }
        if self.about.chars().count() >= MAX_ABOUT {
            mistakes.push(format!("`description` can have {MAX_ABOUT} letters at most"));
        }
        mistakes
    }
}

/// The lines about the skill, and what follows them.
fn split(text: &str) -> Option<(&str, &str)> {
    let (first, rest) = text.split_once('\n')?;
    if first.trim_end() != MARK {
        return None;
    }
    let mut start = 0;
    for line in rest.split_inclusive('\n') {
        if line.trim_end() == MARK {
            return Some((&rest[..start], rest[start + line.len()..].trim()));
        }
        start += line.len();
    }
    None
}

/// The texts by their names. Those below `metadata` are such as `metadata.version`.
fn fields(head: &str) -> BTreeMap<String, String> {
    let mut fields = BTreeMap::new();
    let mut lines = head.lines().peekable();
    while let Some(line) = lines.next() {
        let is_note = line.trim_start().starts_with('#');
        if line.starts_with([' ', '\t']) || is_note {
            continue;
        }
        let Some((name, start)) = line.split_once(':') else { continue };
        // All that belongs to it: the lines that are further to the right, and those that are empty.
        let mut below = Vec::new();
        while let Some(next) = lines.next_if(|it| it.starts_with([' ', '\t', '-']) || it.is_empty())
        {
            below.push(next);
        }
        let (name, start) = (name.trim(), start.trim());
        if start.is_empty() && name == "metadata" {
            for (name, value) in below.iter().filter_map(|line| line.split_once(':')) {
                fields.insert(format!("metadata.{}", unquoted(name)), unquoted(value));
            }
        } else {
            fields.insert(name.into(), value(start, &below));
        }
    }
    fields
}

/// A text that begins behind its name and can go on in the lines below.
fn value(start: &str, below: &[&str]) -> String {
    if start.starts_with('|') {
        let lines: Vec<&str> = below.iter().map(|line| line.trim()).collect();
        return lines.join("\n").trim().into();
    }
    let is_folded = start.starts_with('>');
    let first = if is_folded { "" } else { start };
    let items = below.iter().map(|line| line.trim());
    // The items of a list are only separated.
    let items = items.map(|item| item.strip_prefix("- ").unwrap_or(item));
    let all: Vec<&str> = std::iter::once(first).chain(items).filter(|it| !it.is_empty()).collect();
    let all = all.join(" ");
    if is_folded { all } else { unquoted(&all) }
}

/// Without the quotes around it, or without the note behind it.
fn unquoted(text: &str) -> String {
    let text = text.trim();
    if let Some(rest) = text.strip_prefix('\'')
        && let Some((inside, _)) = rest.rsplit_once('\'')
    {
        return inside.replace("''", "'");
    }
    if let Some(rest) = text.strip_prefix('"')
        && let Some((inside, _)) = rest.rsplit_once('"')
    {
        return inside.replace("\\n", " ").replace("\\\"", "\"").replace("\\\\", "\\");
    }
    text.split_once(" #").map_or(text, |(text, _)| text.trim_end()).into()
}

fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn cut(text: &str, letters: usize) -> String {
    text.chars().take(letters).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn head(lines: &str) -> SkillHead {
        SkillHead::read(&format!("---\n{lines}\n---\nBody")).unwrap().0
    }

    #[test]
    fn a_skill_says_what_it_is_above_its_instructions() {
        let text = "\u{feff}---\r\nname: pdf\r\ndescription: Fills forms.\r\nlicense: MIT\r\n\
                    compatibility: Needs Python\r\nallowed-tools: Bash(git:*) Read\r\nmetadata:\r\n  \
                    author: ana\r\n  version: \"1.0\"\r\n---\r\n\r\n# How\r\n---\r\nmore\r\n";
        let (head, body) = SkillHead::read(text).unwrap();
        assert_eq!(body, "# How\r\n---\r\nmore");
        assert_eq!((&head.name[..], &head.about[..]), ("pdf", "Fills forms."));
        assert_eq!((&head.version[..], &head.author[..]), ("1.0", "ana"));
        assert_eq!((&head.license[..], &head.needs[..]), ("MIT", "Needs Python"));
        assert_eq!(head.tools, "Bash(git:*) Read");
        assert!(head.mistakes("pdf").is_empty());
    }

    #[test]
    fn people_write_a_description_in_many_ways() {
        for lines in [
            "description: Use it: for a & b",
            "description: \"Use it: for a & b\"",
            "description: 'Use it: for a & b' # why",
            "description: Use it: for a & b # why",
            "description: >\n  Use it: for\n  a & b\nlicense: x",
            "description: >-\n  Use it:\n\n  for a & b",
            "description: |\n  Use it: for\n  a & b",
            "description:\n  Use it:\n  for a & b",
            "description: Use it:\n  for a & b",
            "description: \"Use it:\n  for a & b\"",
            "# description: no\ndescription: Use it: for a & b",
        ] {
            assert_eq!(head(lines).about, "Use it: for a & b", "{lines}");
        }
        assert_eq!(head(r#"description: "say \"hi\"""#).about, "say \"hi\"");
        assert_eq!(head("description: it's").about, "it's");
        assert_eq!(head("description: x\nallowed-tools:\n  - Read\n  - Bash").tools, "Read Bash");
        assert_eq!(head("description: x\nallowed-tools:\n- Read\n- Bash").tools, "Read Bash");
        assert_eq!(head("description: x\nversion: 2").version, "2");
    }

    #[test]
    fn without_a_description_it_is_no_skill() {
        for wrong in
            ["", "---", "---\nname: a", "Only text", "---\nname: a\n---\nx", "--- a\n---\n"]
        {
            assert!(SkillHead::read(wrong).is_err(), "{wrong}");
        }
    }

    #[test]
    fn mistakes_are_for_the_author() {
        let mistakes =
            |name: &str| head(&format!("name: {name}\ndescription: x")).mistakes("pdf").len();
        assert_eq!(
            [mistakes("pdf"), mistakes("PDF Tools"), mistakes("a--b"), mistakes("doc")],
            [0, 1, 1, 1]
        );
        assert_eq!(
            head(&format!("name: pdf\ndescription: {}", "é".repeat(2000))).mistakes("pdf").len(),
            1
        );
    }
}
