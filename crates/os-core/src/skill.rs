//! A skill: how to do one kind of work, written down for an agent. It is a folder with the file `SKILL.md`, which
//! begins with a few lines about itself, and it can have other files that the text talks about.
//!
//! ```text
//! ---
//! name: weekly-report
//! description: Writes the report of the week from the notes. Use it when the person asks for a weekly report.
//! ---
//! 1. Read the notes of the last seven days ...
//! ```
//!
//! The format is open and described at <https://agentskills.io>, so the same folder works in other programs. An agent
//! sees only the names and the descriptions of all skills, and reads the rest of one when it needs it.
//!
//! A skill is only text. It gives nobody a right: what an agent may do is decided as without it. Whatever a file says
//! about allowed tools is shown to people, and nothing else.

mod head;

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::error::OsError;
use crate::foreign::Source;
use crate::package::{Package, PackageKind, PackageSource, PackedFile, is_inside};
pub use head::SkillHead;

/// The file that makes a folder a skill.
pub const SKILL_FILE: &str = "SKILL.md";
/// The most that a skill may have, so that nobody waits for it or fills the history with it.
pub const MAX_FILES: usize = 200;
pub const MAX_BYTES: usize = 4 * 1024 * 1024;
/// The longest name, as in the open format.
pub const MAX_NAME: usize = 64;

/// The endings of files that a computer can run.
const SCRIPTS: [&str; 12] =
    ["sh", "bash", "py", "js", "mjs", "ts", "rb", "pl", "ps1", "bat", "cmd", "lua"];

/// A skill of the person, or one that SalmOS brings along.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SavedSkill {
    /// The name, such as `weekly-report`. It is also the name of the folder.
    pub id: String,
    /// The same for people, such as `Weekly report`.
    pub title: String,
    pub head: SkillHead,
    pub files: Vec<SkillFile>,
    /// Whether the agent sees it.
    pub is_on: bool,
    /// It came with SalmOS, so it can only be switched off.
    #[serde(default)]
    pub is_built_in: bool,
    /// Where it is from. `None` for one that the person made.
    #[serde(default)]
    pub source: Option<PackageSource>,
    /// The version that the person has. Without a number of its author, it is the start of a hash.
    #[serde(default)]
    pub version: String,
    /// The version that it could be updated to. Empty when there is none, or the person skipped it.
    #[serde(default)]
    pub update: String,
    /// The version that the person doesn't want.
    #[serde(default)]
    pub skipped: String,
    /// Whose words are in it, when they are not those of the person or their agent. An agent that has read them
    /// asks more often, see [`crate::foreign`].
    #[serde(default)]
    pub foreign: Vec<Source>,
    /// It is from somebody else, but the person has read exactly these files, and they count like their own words.
    #[serde(default)]
    pub is_trusted: bool,
    /// Why no agent can use it, such as a missing description.
    #[serde(default)]
    pub problem: Option<String>,
}

/// A file of a skill, without what is in it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkillFile {
    /// Such as `scripts/chart.py`.
    pub path: String,
    pub bytes: usize,
    /// How many lines it has. None when it is not a text.
    #[serde(default)]
    pub lines: usize,
    /// A computer can run it. The agent asks before that as for any other command.
    #[serde(default)]
    pub is_script: bool,
}

/// A skill in another folder of this computer, that the person can add.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NearbySkill {
    pub path: String,
    pub name: String,
    pub about: String,
}

impl Package {
    /// Makes a package out of the files of a skill. `folder` is the name of the folder that they were in, for
    /// a skill that doesn't say its own.
    ///
    /// Without a version of its author it has none. Everything else about it stays in [`SKILL_FILE`].
    pub fn of_skill(folder: &str, files: BTreeMap<String, PackedFile>) -> Result<Package, OsError> {
        check_size(&files)?;
        if let Some(path) = files.keys().find(|path| !is_inside(path)) {
            return Err(OsError::Invalid(format!("`{path}` is no path inside of the skill")));
        }
        let text = match files.get(SKILL_FILE) {
            Some(PackedFile::Text(text)) => text,
            _ => return Err(OsError::Invalid(format!("a skill needs the file {SKILL_FILE}"))),
        };
        let (head, _) = SkillHead::read(text)?;
        let id = skill_id(if head.name.is_empty() { folder } else { &head.name });
        if id.is_empty() {
            return Err(OsError::Invalid(format!("the skill has no `name` in {SKILL_FILE}")));
        }
        Ok(Package {
            name: title_of(&id),
            id,
            version: head.version,
            about: head.about,
            kind: PackageKind::Skill,
            entry: SKILL_FILE.into(),
            files,
            ..Package::default()
        })
    }

    /// The files of a skill as a list for people.
    pub fn skill_files(&self) -> Vec<SkillFile> {
        self.files.iter().map(|(path, file)| SkillFile::of(path, file)).collect()
    }
}

impl SkillFile {
    fn of(path: &str, file: &PackedFile) -> SkillFile {
        let starts_program = matches!(file, PackedFile::Text(text) if text.starts_with("#!"));
        SkillFile {
            path: path.into(),
            bytes: size_of(file),
            lines: match file {
                PackedFile::Text(text) => text.lines().count().max(1),
                PackedFile::Bytes { .. } => 0,
            },
            is_script: starts_program || is_script(path),
        }
    }
}

fn is_script(path: &str) -> bool {
    let ending = path.rsplit_once('.').map(|(_, ending)| ending.to_lowercase());
    ending.is_some_and(|ending| SCRIPTS.contains(&ending.as_str()))
}

fn size_of(file: &PackedFile) -> usize {
    match file {
        PackedFile::Text(text) => text.len(),
        PackedFile::Bytes { base64 } => base64.len() / 4 * 3,
    }
}

/// Fails for more than any skill should have.
pub fn check_size(files: &BTreeMap<String, PackedFile>) -> Result<(), OsError> {
    let bytes: usize = files.values().map(size_of).sum();
    if files.len() > MAX_FILES || bytes > MAX_BYTES {
        let most = MAX_BYTES / 1024 / 1024;
        let problem = format!("a skill can have {MAX_FILES} files and {most} MB at most");
        return Err(OsError::Invalid(problem));
    }
    Ok(())
}

/// The name of a skill as the open format wants it: small letters, digits and single hyphens.
pub fn skill_id(name: &str) -> String {
    let mut id = String::new();
    for letter in name.chars() {
        if letter.is_ascii_alphanumeric() {
            id.push(letter.to_ascii_lowercase());
        } else if !id.is_empty() && !id.ends_with('-') {
            id.push('-');
        }
    }
    id.truncate(MAX_NAME);
    id.trim_end_matches('-').into()
}

/// What a skill does, and the rest of its description. That one mostly says when to use it, which is for the agent.
pub fn about_parts(about: &str) -> (&str, &str) {
    let (first, rest) = about.split_once(". ").unwrap_or((about, ""));
    (first.trim_end_matches('.'), rest.trim())
}

/// `weekly-report` as people write it.
pub fn title_of(id: &str) -> String {
    let mut title = id.replace('-', " ");
    if let Some(first) = title.get_mut(..1) {
        first.make_ascii_uppercase();
    }
    title
}

#[cfg(test)]
mod tests {
    use super::*;

    fn package(folder: &str, files: &[(&str, &str)]) -> Result<Package, OsError> {
        let file =
            |(path, text): &(&str, &str)| (path.to_string(), PackedFile::Text(text.to_string()));
        Package::of_skill(folder, files.iter().map(file).collect())
    }

    #[test]
    fn a_folder_with_a_skill_is_a_package() {
        let text = "---\nname: pdf-forms\ndescription: Fills forms\n---\nDo it.";
        let files =
            [(SKILL_FILE, text), ("scripts/fill.py", ""), ("run", "#!/bin/sh"), ("a.md", "")];
        let skill = package("x", &files).unwrap();
        assert_eq!((&skill.id[..], &skill.name[..]), ("pdf-forms", "Pdf forms"));
        assert_eq!((&skill.about[..], skill.has_manifest()), ("Fills forms", false));
        assert_eq!(
            about_parts("Fills forms. Use it for a. pdf."),
            ("Fills forms", "Use it for a. pdf.")
        );
        assert_eq!(about_parts("Fills forms."), ("Fills forms", ""));
        let scripts = skill.skill_files().into_iter().filter(|it| it.is_script);
        let scripts: Vec<String> = scripts.map(|it| it.path).collect();
        assert_eq!(scripts, ["run", "scripts/fill.py"]);
    }

    #[test]
    fn a_skill_without_a_name_has_that_of_its_folder() {
        let text = "---\ndescription: x\n---\n";
        assert_eq!(package("My Skill_2", &[(SKILL_FILE, text)]).unwrap().id, "my-skill-2");
        assert!(package("...", &[(SKILL_FILE, text)]).is_err());
        assert!(package("x", &[("readme.md", text)]).is_err());
        assert!(package("x", &[(SKILL_FILE, "Only text")]).is_err());
        assert!(package("x", &[(SKILL_FILE, text), ("../y", "")]).is_err());
    }

    #[test]
    fn a_skill_has_an_end() {
        let text = "---\nname: a\ndescription: x\n---\n";
        let large = "x".repeat(MAX_BYTES);
        assert!(package("a", &[(SKILL_FILE, text), ("a", &large)]).is_err());
        let names: Vec<String> = (0..MAX_FILES).map(|it| it.to_string()).collect();
        let mut files: Vec<(&str, &str)> = names.iter().map(|it| (it.as_str(), "")).collect();
        files.push((SKILL_FILE, text));
        assert!(package("a", &files).is_err());
    }
}
