//! The folder with the person's skills: one folder for each, in the open format, so that other programs and editors
//! can use them too. SalmOS adds one hidden file, see [`Note`].
//!
//! A folder without that file is there because the person put it there by hand, so it is theirs.

use std::collections::BTreeMap;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use base64::{Engine, engine::general_purpose::STANDARD};
use os_core::skill::{SKILL_FILE, SkillHead, check_size, skill_id, title_of};
use os_core::{OsError, Package, PackageSource, PackedFile, SavedSkill, Source, tr, tr_with};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::built_in::BUILT_IN;
use super::folder::{failed, read_folder};

/// The file with the [`Note`] about a skill.
pub(super) const NOTE: &str = ".salmos.json";

/// What SalmOS knows about a skill, beside its files.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Note {
    /// Where its updates come from. `None` for the person's own.
    pub source: Option<PackageSource>,
    pub version: String,
    /// The version that the person doesn't want.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub skipped: String,
    /// Whose words are in it.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub marks: Vec<Source>,
    /// The [`Kept::fingerprint`] of the files that the person has read and trusts. Any other file ends that.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub trusted: String,
}

/// A skill with everything that belongs to it. As a text, it is what the history remembers.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Kept {
    pub note: Note,
    pub files: BTreeMap<String, PackedFile>,
}

impl Kept {
    pub fn to_text(&self) -> Result<String, OsError> {
        Ok(serde_json::to_string(self)?)
    }

    pub fn from_text(text: &str) -> Result<Kept, OsError> {
        Ok(serde_json::from_str(text)?)
    }

    /// Which files these are, with their names.
    pub fn fingerprint(&self) -> String {
        let mut hash = Sha256::new();
        for (path, file) in &self.files {
            let bytes = bytes_of(file);
            hash.update(format!("{path}\n{}\n", bytes.len()));
            hash.update(bytes);
        }
        hash.finalize().iter().map(|byte| format!("{byte:02x}")).collect()
    }

    /// Whose words an agent reads in it.
    fn foreign(&self) -> Vec<Source> {
        let is_trusted = !self.note.trusted.is_empty() && self.note.trusted == self.fingerprint();
        if is_trusted { Vec::new() } else { self.note.marks.clone() }
    }
}

pub(super) fn bytes_of(file: &PackedFile) -> Vec<u8> {
    match file {
        PackedFile::Text(text) => text.clone().into_bytes(),
        PackedFile::Bytes { base64 } => STANDARD.decode(base64).unwrap_or_default(),
    }
}

/// When the files that matter were changed last, to see that somebody else did something here. With their sizes,
/// because two changes shortly after each other can have the same time on Windows.
type Stamp = Vec<(String, [Option<(SystemTime, u64)>; 3])>;

pub struct SkillShelf {
    folder: PathBuf,
    /// Sorted by id.
    skills: Vec<SavedSkill>,
    stamp: Stamp,
}

impl SkillShelf {
    /// Without the folder, there are only the skills that SalmOS brings along.
    pub fn open(folder: PathBuf) -> Self {
        let mut shelf = SkillShelf { folder, skills: Vec::new(), stamp: Vec::new() };
        shelf.load();
        shelf
    }

    pub fn folder(&self) -> &Path {
        &self.folder
    }

    pub fn skills(&self) -> impl Iterator<Item = &SavedSkill> {
        self.skills.iter()
    }

    pub fn find(&self, id: &str) -> Option<&SavedSkill> {
        self.skills.iter().find(|skill| skill.id == id)
    }

    /// The same, but not one that SalmOS brought along.
    pub fn own(&self, id: &str) -> Option<&SavedSkill> {
        self.find(id).filter(|skill| !skill.is_built_in)
    }

    /// Reads the folder again if somebody changed it. Returns whether there is something new.
    pub fn refresh(&mut self) -> bool {
        if self.stamp == self.look() {
            return false;
        }
        let before = std::mem::take(&mut self.skills);
        self.load();
        before != self.skills
    }

    /// All files of a skill as they are now.
    pub fn kept(&self, id: &str) -> Result<Kept, OsError> {
        let Some(skill) = self.find(id) else {
            return Err(OsError::Invalid(tr_with("there is no skill {name}", &[("name", &id)])));
        };
        if skill.is_built_in {
            let text = BUILT_IN.iter().find(|(name, _)| *name == id).map_or("", |(_, text)| text);
            let files = [(SKILL_FILE.to_string(), PackedFile::Text(text.into()))].into();
            return Ok(Kept { note: Note::default(), files });
        }
        self.read(id)
    }

    /// The text of one file.
    pub fn text(&self, id: &str, file: &str) -> Result<String, OsError> {
        let kept = self.kept(id)?;
        match kept.files.get(file) {
            Some(PackedFile::Text(text)) => Ok(text.clone()),
            Some(PackedFile::Bytes { .. }) => {
                Err(OsError::Invalid(tr("that file is no text").into()))
            }
            None => {
                Err(OsError::Invalid(tr_with("the skill has no file {file}", &[("file", &file)])))
            }
        }
    }

    /// Whose words are in a skill, by the files that are there now.
    pub fn foreign(&self, id: &str) -> Vec<Source> {
        self.kept(id).map(|kept| kept.foreign()).unwrap_or_default()
    }

    /// Writes a skill, or removes it without one. A crash in the middle leaves no half of it.
    pub fn put(&mut self, id: &str, kept: Option<&Kept>) -> Result<(), OsError> {
        if id.is_empty() || skill_id(id) != id {
            return Err(OsError::Invalid(format!("`{id}` is no name for a skill")));
        }
        let place = self.folder.join(id);
        let old = self.folder.join(format!(".{id}.old"));
        let new = self.folder.join(format!(".{id}.new"));
        [&old, &new].into_iter().try_for_each(|rest| remove(rest))?;
        if let Some(kept) = kept {
            write(&new, kept)?;
        }
        match fs::rename(&place, &old) {
            Err(error) if error.kind() == ErrorKind::NotFound => {}
            result => result.map_err(|error| failed(&place, &error))?,
        }
        if kept.is_some() {
            fs::rename(&new, &place).map_err(|error| failed(&place, &error))?;
        }
        remove(&old)?;
        self.load();
        Ok(())
    }

    fn load(&mut self) {
        self.stamp = self.look();
        let names = self.stamp.iter().map(|(name, _)| name);
        let mut skills: Vec<SavedSkill> = names.map(|id| self.saved(id)).collect();
        for (id, text) in BUILT_IN {
            if skills.iter().any(|skill| skill.id == *id) {
                continue;
            }
            let files = [(SKILL_FILE.to_string(), PackedFile::Text((*text).into()))].into();
            let kept = Kept { note: Note::default(), files };
            skills.push(SavedSkill { is_built_in: true, ..describe(id, Ok(kept)) });
        }
        skills.sort_by(|a, b| a.id.cmp(&b.id));
        self.skills = skills;
    }

    fn saved(&self, id: &str) -> SavedSkill {
        describe(id, self.read(id))
    }

    fn read(&self, id: &str) -> Result<Kept, OsError> {
        let folder = self.folder.join(id);
        let note = match fs::read_to_string(folder.join(NOTE)) {
            Ok(text) => serde_json::from_str(&text)?,
            Err(error) if error.kind() == ErrorKind::NotFound => Note::default(),
            Err(error) => return Err(failed(&folder, &error)),
        };
        Ok(Kept { note, files: read_folder(&folder)? })
    }

    /// The folders that are skills, sorted, with when they changed.
    fn look(&self) -> Stamp {
        let entries = fs::read_dir(&self.folder).into_iter().flatten().flatten();
        let mut stamp: Stamp = entries
            .filter_map(|entry| {
                let name = entry.file_name().to_string_lossy().into_owned();
                let place = entry.path();
                let is_skill = skill_id(&name) == name && place.join(SKILL_FILE).is_file();
                let changed = |place: PathBuf| {
                    let about = fs::metadata(place).ok()?;
                    Some((about.modified().ok()?, about.len()))
                };
                let (head, note) = (place.join(SKILL_FILE), place.join(NOTE));
                is_skill.then(|| (name, [changed(place), changed(head), changed(note)]))
            })
            .collect();
        stamp.sort();
        stamp
    }
}

/// One that can't be read is there all the same, because the person may want to repair or remove it.
fn describe(id: &str, kept: Result<Kept, OsError>) -> SavedSkill {
    let mut skill = SavedSkill {
        id: id.into(),
        title: title_of(id),
        head: SkillHead::default(),
        files: Vec::new(),
        is_on: true,
        is_built_in: false,
        source: None,
        version: String::new(),
        update: String::new(),
        skipped: String::new(),
        foreign: Vec::new(),
        is_trusted: false,
        problem: None,
    };
    let read = kept.and_then(|kept| {
        skill.foreign = kept.foreign();
        skill.is_trusted = !kept.note.marks.is_empty() && skill.foreign.is_empty();
        (skill.source, skill.version) = (kept.note.source.clone(), kept.note.version.clone());
        skill.skipped = kept.note.skipped.clone();
        let package = Package::of_skill(id, kept.files)?;
        skill.files = package.skill_files();
        if skill.version.is_empty() {
            skill.version = package.version.clone();
        }
        Ok(SkillHead::read(package.code().unwrap_or_default())?.0)
    });
    match read {
        Ok(head) => skill.head = head,
        Err(error) => skill.problem = Some(error.reason()),
    }
    skill
}

fn write(folder: &Path, kept: &Kept) -> Result<(), OsError> {
    check_size(&kept.files)?;
    let note = serde_json::to_string_pretty(&kept.note)? + "\n";
    fs::create_dir_all(folder).map_err(|error| failed(folder, &error))?;
    // The open format has no word for the note, so it is not among the files.
    let files = kept.files.iter().filter(|(path, _)| *path != NOTE);
    let files = files.map(|(path, file)| (path.as_str(), bytes_of(file)));
    for (path, bytes) in files.chain([(NOTE, note.into_bytes())]) {
        let place = folder.join(path);
        let is_program = bytes.starts_with(b"#!");
        fs::create_dir_all(place.parent().unwrap_or(folder))
            .and_then(|()| fs::write(&place, bytes))
            .and_then(|()| if is_program { let_run(&place) } else { Ok(()) })
            .map_err(|error| failed(&place, &error))?;
    }
    Ok(())
}

/// The text of a skill can say `scripts/chart.py`, and not with which program.
#[cfg(unix)]
fn let_run(place: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(place, fs::Permissions::from_mode(0o755))
}

#[cfg(not(unix))]
fn let_run(_: &Path) -> std::io::Result<()> {
    Ok(())
}

/// A folder, or the link that a person made to one.
fn remove(place: &Path) -> Result<(), OsError> {
    match fs::remove_dir_all(place) {
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(()),
        result => result.map_err(|error| failed(place, &error)),
    }
}
