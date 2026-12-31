//! The skills of the agent: how to do one kind of work, as text. See [`os_core::skill`].
//!
//! - `shelf`: the folder with the person's skills, one folder for each, and the ones that SalmOS brings along.
//! - `folder`: the files of a skill in a folder or in a file of this computer.
//! - `tool`: how an agent finds and reads them.
//! - `updates`: new versions of those that came from a repository or a link.
//!
//! Only the person decides which skills there are, and each change is a step in the history. The folder is outside of
//! the workspace, where no app and no agent can change it.
//!
//! What somebody else wrote stays somebody else's words. An agent that reads it asks before each change, as after
//! reading a web page, until the person says that they have read exactly these files and trust them. No skill gives a
//! right by itself, whatever is in it.

mod built_in;
mod folder;
mod shelf;
#[cfg(test)]
mod tests;
mod tool;
mod updates;

use std::fs;
use std::path::Path;

use os_core::package::Address;
use os_core::skill::{SKILL_FILE, SkillHead, skill_id, title_of};
use os_core::{
    Capability, ChangeKind, Command, Message, NearbySkill, OsError, Package, PackageSource,
    PackedFile, SavedSkill, Source, fill, tr, tr_with,
};
use serde_json::json;

use crate::desktop::text;
use crate::drawer::part;
use crate::effects::{Outcome, PACKAGE_READ, Request, with_slashes};
use crate::origin::add_all;
use crate::runtime::Runtime;
pub(crate) use folder::is_outside;
use folder::nearby;
pub use folder::{Unpack, from_home, read_folder, read_path};
pub use shelf::{Kept, Note, SkillShelf};
pub(crate) use updates::{KEY, all_texts, id_in_key};

/// Where exported skills go in the workspace, and where an agent writes a new one.
pub(crate) const EXPORTS: &str = "skills";
/// The answers to [`Command::FindSkills`] and [`Command::ReadSkill`].
pub(crate) const SKILLS_FOUND: &str = "skills_found";
pub(crate) const SKILL_READ: &str = "skill_read";

impl Runtime {
    /// Every skill, sorted by name.
    pub(crate) fn skills(&self) -> Vec<SavedSkill> {
        let mut skills: Vec<SavedSkill> = self.skill_shelf.skills().cloned().collect();
        for skill in &mut skills {
            skill.is_on = self.is_skill_on(&skill.id);
            skill.update = self.updates.of_skill(skill);
            if let Some(title) = built_in::title(&skill.id).filter(|_| skill.is_built_in) {
                skill.title = title.into();
            }
        }
        skills
    }

    pub(crate) fn is_skill_on(&self, id: &str) -> bool {
        self.settings.skills.get(id).copied().unwrap_or(true)
    }

    /// Somebody may have changed the folder, such as `salmos skill add` or the person with an editor.
    pub(crate) fn look_at_skills(&mut self) {
        if self.skill_shelf.refresh() {
            self.version += 1;
        }
    }

    /// `os.add_skill`: keeps a skill that the person has looked at. The message carries the package itself, because
    /// there could be another one by now.
    ///
    /// Another version of a skill that is there takes its place, and so does any other one with `replace`.
    pub(crate) fn add_skill(&mut self, message: &Message) -> Result<(), OsError> {
        let source: PackageSource = part(message, "source")?;
        let marks = self.marks_of_skill(&source);
        let (package, kept) = to_keep(part(message, "package")?, source.clone(), marks)?;
        let (id, title) = (package.id, package.name);
        let old = self.skill_shelf.own(&id);
        let same = old.and_then(|it| it.source.as_ref()).is_some_and(|it| it.is_same_app(&source));
        if old.is_some() && !same && message.payload["replace"] != true {
            return Err(OsError::Invalid(tr_with(
                "you have another skill with the name {title}",
                &[("title", &title)],
            )));
        }
        let label =
            if same { tr("Updated the skill {title}") } else { tr("Added the skill {title}") };
        let label = fill(label, &[("title", &title)]);
        self.put_skill(message, &id, Some(kept), label)?;
        self.forget_update(&id)?;
        self.switch(&id, true)
    }

    /// Whose words are in what comes from there.
    fn marks_of_skill(&self, source: &PackageSource) -> Vec<Source> {
        match source {
            // The files in the workspace have marks of their own, and one of them is enough.
            PackageSource::File { path } if !folder::is_outside(path) => self.foreign_folder(path),
            source => {
                let mut marks = Vec::new();
                add_all(&mut marks, self.marks_of_package(source));
                marks
            }
        }
    }

    /// `os.remove_skill`: takes a skill away. A changed one that SalmOS brought along is the original again.
    pub(crate) fn remove_skill(&mut self, message: &Message) -> Result<(), OsError> {
        let id = text(message, "skill")?.to_string();
        let label = tr_with("Removed the skill {title}", &[("title", &self.own_skill(&id)?.title)]);
        self.put_skill(message, &id, None, label)
    }

    /// `os.switch_skill`: whether the agent sees a skill.
    pub(crate) fn switch_skill(&mut self, message: &Message) -> Result<(), OsError> {
        let id = text(message, "skill")?.to_string();
        self.skill(&id)?;
        let is_on = message.payload["checked"].as_bool();
        self.switch(&id, is_on.unwrap_or(!self.is_skill_on(&id)))
    }

    /// Every skill is on without a word in the settings.
    fn switch(&mut self, id: &str, is_on: bool) -> Result<(), OsError> {
        let is_new = if is_on {
            self.settings.skills.remove(id).is_some()
        } else {
            self.settings.skills.insert(id.into(), false) != Some(false)
        };
        if is_new {
            self.version += 1;
            self.save_settings()?;
        }
        Ok(())
    }

    /// `os.write_skill`: the person wrote the text of a skill, a new one without `skill`. The other files stay, and
    /// so does the mark of whoever wrote them, but there are no updates any more.
    pub(crate) fn write_skill(&mut self, message: &Message) -> Result<(), OsError> {
        let new = message.text("text").unwrap_or_default().to_string();
        let (head, _) = SkillHead::read(&new)?;
        let known = message.text("skill").map(String::from);
        let id = known.clone().unwrap_or_else(|| skill_id(&head.name));
        if id.is_empty() {
            return Err(OsError::Invalid(tr("the skill needs a name").into()));
        }
        let title = title_of(&id);
        let mut kept = match known {
            Some(_) => self.skill_shelf.kept(&id)?,
            None if self.skill_shelf.find(&id).is_some() => {
                return Err(OsError::Invalid(tr_with(
                    "you have another skill with the name {title}",
                    &[("title", &title)],
                )));
            }
            None => Kept::default(),
        };
        kept.files.insert(SKILL_FILE.into(), PackedFile::Text(new));
        // The person read what is there now, but trust is a decision of its own.
        kept.note.trusted.clear();
        // The next version of its author would take the place of this one.
        kept.note.source = None;
        let label = tr_with("Changed the skill {title}", &[("title", &title)]);
        self.put_skill(message, &id, Some(kept), label)
    }

    /// `os.trust_skill`: from now on, exactly these files count like the person's own words, or not any more.
    pub(crate) fn trust_skill(&mut self, message: &Message) -> Result<(), OsError> {
        let id = text(message, "skill")?.to_string();
        let title = self.own_skill(&id)?.title.clone();
        let mut kept = self.skill_shelf.kept(&id)?;
        let is_trusted = message.payload["checked"] == true;
        kept.note.trusted = if is_trusted { kept.fingerprint() } else { String::new() };
        let label = if is_trusted {
            tr("Trusted the skill {title}")
        } else {
            tr("Stopped trusting the skill {title}")
        };
        self.put_skill(message, &id, Some(kept), fill(label, &[("title", &title)]))
    }

    /// `os.export_skill`: writes the files of a skill to a folder in the workspace, as if the window had done it. The
    /// folder works in a repository and in other programs.
    pub(crate) fn export_skill(&mut self, message: &Message) -> Result<(), OsError> {
        let id = text(message, "skill")?.to_string();
        let (files, marks) = (self.skill_shelf.kept(&id)?.files, self.skill(&id)?.foreign.clone());
        for (path, file) in files {
            let path = format!("{EXPORTS}/{id}/{path}");
            self.mark_files([path.as_str()], &marks);
            let PackedFile::Text(content) = file else {
                // One that is there already stays.
                self.bring_file(&path, &file, &marks);
                continue;
            };
            self.submit(
                Request {
                    actor: message.actor.clone(),
                    window_id: message.window_id.clone(),
                    command: Command::WriteFile { path, content },
                    code_was_patched: false,
                    step: None,
                    ticket: None,
                },
                &[Capability::FsWrite],
            );
        }
        Ok(())
    }

    fn skill(&self, id: &str) -> Result<&SavedSkill, OsError> {
        let missing = || OsError::Invalid(tr_with("there is no skill {name}", &[("name", &id)]));
        self.skill_shelf.find(id).ok_or_else(missing)
    }

    /// One that the person has, and not one of SalmOS.
    fn own_skill(&self, id: &str) -> Result<&SavedSkill, OsError> {
        let skill = self.skill(id)?;
        if skill.is_built_in {
            let problem = tr("this skill belongs to SalmOS. You can only switch it off");
            return Err(OsError::Invalid(problem.into()));
        }
        Ok(skill)
    }

    /// Changes the folder, and remembers how it was before.
    fn put_skill(
        &mut self,
        message: &Message,
        id: &str,
        after: Option<Kept>,
        label: String,
    ) -> Result<(), OsError> {
        let own = self.skill_shelf.own(id).is_some();
        let before = own.then(|| self.skill_shelf.kept(id)?.to_text()).transpose()?;
        let after = after.map(|kept| kept.to_text()).transpose()?;
        self.restore_skill(id, after.as_deref())?;
        let kind = ChangeKind::SkillChanged { skill: id.into(), before, after };
        self.record(self.last_seq(), &message.actor.clone().into(), &message.window_id, label, kind)
    }

    /// For the history too.
    pub(crate) fn restore_skill(&mut self, id: &str, text: Option<&str>) -> Result<(), OsError> {
        self.version += 1;
        self.skill_shelf.put(id, text.map(Kept::from_text).transpose()?.as_ref())
    }

    /// Carries out [`Command::ReadFolder`] on this computer. Whoever calls it is the person.
    pub(crate) fn read_skill_folder(&mut self, request: Request, words: String) {
        // The folder is the skill, whichever way they name it, and the marks of all of its files count.
        let folder = match Path::new(&words).parent() {
            Some(folder) if words == SKILL_FILE => folder.join(".").to_string_lossy().into_owned(),
            Some(folder) if Path::new(&words).ends_with(SKILL_FILE) => {
                folder.to_string_lossy().into_owned()
            }
            _ => words.clone(),
        };
        let place = if folder::is_outside(&words) {
            folder::real_place(&words).map(|place| (place, None))
        } else {
            self.workspace.find_file(&words).map(|place| (place, Some(self.workspace.clone())))
        };
        let (place, workspace) = match place {
            Ok(place) => place,
            Err(error) => return self.finish(request, Err(error)),
        };
        let unpack = self.unpack;
        self.run_in_background(request, move || {
            let package = match workspace {
                None => read_path(&place, unpack)?,
                Some(workspace) => {
                    let spot = workspace.real_spot(&place);
                    let (root, path) = spot.map_err(|error| folder::failed(&place, &error))?;
                    folder::read_at(&place, root, &path, unpack)?
                }
            };
            let source = PackageSource::File { path: folder };
            let payload = json!({ "address": words, "package": package, "source": source });
            Ok(Outcome { msg_type: PACKAGE_READ, payload, ..Outcome::default() })
        });
    }

    /// Carries out [`Command::FindSkills`]: those of other programs, and those
    /// that the agent wrote for the person into their folder. Without what the person has already.
    pub(crate) fn find_skills(&mut self, request: Request) {
        let places = self.skill_places.clone();
        let workspace = self.workspace.clone();
        let own = self.workspace.find_file(EXPORTS).ok().filter(|place| place.is_dir());
        let known: Vec<String> = self.skill_shelf.skills().map(|skill| skill.id.clone()).collect();
        self.run_in_background(request, move || {
            let places: Vec<&Path> = places.iter().map(|place| place.as_path()).collect();
            let read_own = |file: &Path| {
                let path = file.strip_prefix(workspace.root()).ok()?;
                workspace.read(&with_slashes(path)).ok()
            };
            let mut found: Vec<NearbySkill> =
                own.iter().flat_map(|own| nearby(&[own], read_own)).collect();
            for skill in &mut found {
                let name = Path::new(&skill.path).file_name().unwrap_or_default();
                skill.path = format!("{EXPORTS}/{}", name.to_string_lossy());
            }
            for skill in nearby(&places, |file| fs::read_to_string(file).ok()) {
                if !found.iter().any(|known| known.name == skill.name) {
                    found.push(skill);
                }
            }
            found.retain(|skill| !known.contains(&skill_id(&skill.name)));
            Ok(Outcome {
                msg_type: SKILLS_FOUND,
                payload: json!({ "skills": found }),
                ..Outcome::default()
            })
        });
    }

    /// Carries out [`Command::ReadSkill`].
    pub(crate) fn show_skill(&self, id: &str, file: &str) -> Result<Outcome, OsError> {
        let text = self.skill_shelf.text(id, file)?;
        Ok(Outcome {
            msg_type: SKILL_READ,
            payload: json!({ "skill": id, "file": file, "text": text }),
            ..Outcome::default()
        })
    }
}

/// What the shelf keeps of a skill that somebody gave the person. With nobody else's words in it, it is the person's
/// own: also what the agent wrote for them in their folder.
pub fn to_keep(
    package: Package,
    source: PackageSource,
    marks: Vec<Source>,
) -> Result<(Package, Kept), OsError> {
    package.fits()?;
    let version = package.version.clone();
    let mut package = Package::of_skill(&package.id, package.files)?;
    if !version.is_empty() {
        package.version = version;
    }
    let source = (!marks.is_empty()).then_some(source);
    let note = Note { version: package.version.clone(), source, marks, ..Note::default() };
    let kept = Kept { note, files: package.files.clone() };
    Ok((package, kept))
}

/// Whether words that a person typed name a folder or a file of this computer, and no address in the web.
pub(crate) fn is_place(words: &str) -> bool {
    folder::is_outside(words) || words.ends_with(".zip") && Address::read(words).is_none()
}
