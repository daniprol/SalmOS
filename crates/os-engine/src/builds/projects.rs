//! The builds, and the folder where they are kept. It is outside of the workspace, so that no app and
//! no agent can reach it with its usual tools.
//!
//! | In the folder of a build | What it is |
//! | :-- | :-- |
//! | `build.json` | [`Build`]: all that the person can know about it |
//! | `code/` | Its files, with the paths that they have in [`Files`] |
//! | `trial/` | The practice files of the app while the person tries it |
//! | `checks/` | The practice files of the checks that run now |
//!
//! A removed build goes to `.trash/`, because removing it can't be undone. Nothing in SalmOS looks
//! there, but a person can get it back by hand.

use std::fs;
use std::path::{Path, PathBuf};

use os_core::{Build, BuildPart, BuildState, Checks, OsError, UiNode};

use super::Report;
use super::code::{Files, one_file, parts};
use super::paths::{check_limits, check_path, replace_once};
use crate::drawer::{is_safe, read, slug};
use crate::effects::Workspace;

const RECORD: &str = "build.json";
const CODE: &str = "code";
const TRASH: &str = ".trash";

/// One build with its code.
#[derive(Debug, Clone, PartialEq)]
pub struct Project {
    pub build: Build,
    pub files: Files,
    /// The files that the agent read or changed, the last one at the end.
    pub used: Vec<String>,
    /// What the person would see first, from the last check that could start the app.
    pub view: Option<UiNode>,
    /// The version that the agent called done although it is not. The second time, it may stop.
    pub refused: Option<u64>,
}

impl Project {
    fn new(build: Build, files: Files) -> Self {
        Project { build, files, used: Vec::new(), view: None, refused: None }
    }

    /// The app as one file, for the drawer and for a trial. The tags in the drawer are the person's,
    /// so a first line with tags is no part of it.
    pub fn code(&self) -> String {
        read(&one_file(&self.files)).1.into()
    }

    pub fn file(&self, path: &str) -> Result<&str, OsError> {
        let text = self.files.get(path).map(String::as_str);
        text.ok_or_else(|| {
            let known: Vec<&str> = self.files.keys().map(String::as_str).collect();
            OsError::Invalid(format!("there is no file `{path}`, only {}", known.join(", ")))
        })
    }
}

pub struct Projects {
    folder: PathBuf,
    /// The one that changed last is the first.
    list: Vec<Project>,
}

impl Projects {
    /// Without the folder there are no builds. One that can't be read is left out, and its folder
    /// stays as it is.
    pub fn open(folder: PathBuf) -> Self {
        let entries = fs::read_dir(&folder).into_iter().flatten().flatten();
        let mut list: Vec<Project> = entries.filter_map(|entry| load(&entry.path())).collect();
        list.sort_by_key(|project| std::cmp::Reverse(project.build.at_ms));
        Projects { folder, list }
    }

    pub fn iter(&self) -> impl Iterator<Item = &Project> {
        self.list.iter()
    }

    pub fn get(&self, id: &str) -> Result<&Project, OsError> {
        let project = self.list.iter().find(|project| project.build.id == id);
        project.ok_or_else(|| OsError::Invalid(format!("there is no build `{id}`")))
    }

    /// Adds a build under an id that no other build has or had, as long as its folder is there.
    pub fn add(&mut self, build: Build, files: Files) -> Result<String, OsError> {
        let name = slug(&build.title);
        let numbered = (2..).map(|number| format!("{name}-{number}"));
        let is_free = |id: &String| self.folder.join(id).symlink_metadata().is_err();
        let id = std::iter::once(name.clone()).chain(numbered).find(is_free).unwrap_or(name);
        let build = Build { id: id.clone(), parts: parts_of(&files), ..build };
        self.save(&build)?;
        let folder = Workspace::open(&self.folder_of(&id, CODE))?;
        for (path, text) in &files {
            folder.write(path, text)?;
        }
        self.list.insert(0, Project::new(build, files));
        Ok(id)
    }

    /// Writes a file, a new one or all of an old one.
    pub fn write(&mut self, id: &str, path: &str, text: &str, now_ms: u64) -> Result<(), OsError> {
        check_path(path)?;
        let mut files = self.get(id)?.files.clone();
        files.insert(path.into(), text.into());
        check_limits(&files, path)?;
        self.change_code(id, files, now_ms, |folder| folder.write(path, text).map(drop))
    }

    pub fn edit(
        &mut self,
        id: &str,
        path: &str,
        (old, new): (&str, &str),
        now_ms: u64,
    ) -> Result<(), OsError> {
        let text = replace_once(path, self.get(id)?.file(path)?, old, new)?;
        self.write(id, path, &text, now_ms)
    }

    pub fn delete(&mut self, id: &str, path: &str, now_ms: u64) -> Result<(), OsError> {
        let project = self.get(id)?;
        project.file(path)?;
        let mut files = project.files.clone();
        files.remove(path);
        self.change_code(id, files, now_ms, |folder| match folder.existing(path) {
            Ok(file) => fs::remove_file(file).map_err(|error| OsError::File(error.to_string())),
            // Somebody else removed it already.
            Err(_) => Ok(()),
        })
    }

    /// The agent has read or changed this file, so it sees its text from now on.
    pub fn use_file(&mut self, id: &str, path: &str) {
        if let Some(project) = self.find_mut(id) {
            project.used.retain(|used| used != path);
            project.used.push(path.into());
        }
    }

    /// The agent wanted to end too early.
    pub fn refuse(&mut self, id: &str) {
        if let Some(project) = self.find_mut(id) {
            project.refused = Some(project.build.version);
        }
    }

    fn find_mut(&mut self, id: &str) -> Option<&mut Project> {
        self.list.iter_mut().find(|project| project.build.id == id)
    }

    /// The one place where code changes. What was checked is not this code any more, and
    /// `build.json` says so before the file changes, in case that the computer stops between the two.
    fn change_code(
        &mut self,
        id: &str,
        files: Files,
        now_ms: u64,
        store: impl FnOnce(&Workspace) -> Result<(), OsError>,
    ) -> Result<(), OsError> {
        let project = self.get(id)?.clone();
        if project.build.state != BuildState::Working {
            let text = format!("nobody works on `{id}` now, so its code can't change");
            return Err(OsError::Invalid(text));
        }
        if project.files == files {
            return Ok(());
        }
        let build = Build {
            version: project.build.version + 1,
            checks: None,
            parts: parts_of(&files),
            at_ms: now_ms,
            ..project.build.clone()
        };
        self.save(&build)?;
        store(&Workspace::open(&self.folder_of(id, CODE))?)?;
        self.put_first(Project { build, files, ..project });
        Ok(())
    }

    /// Changes what is known about a build. Its code and its version stay.
    pub fn change(
        &mut self,
        id: &str,
        now_ms: u64,
        change: impl FnOnce(&mut Build),
    ) -> Result<(), OsError> {
        let mut project = self.get(id)?.clone();
        change(&mut project.build);
        project.build.at_ms = now_ms;
        self.save(&project.build)?;
        self.put_first(project);
        Ok(())
    }

    /// A build is only ready when the checks of just this code found nothing. That it is installed
    /// is not stored: the drawer knows it.
    pub fn set_state(&mut self, id: &str, state: BuildState, now_ms: u64) -> Result<(), OsError> {
        let build = &self.get(id)?.build;
        let problem = match (&state, &build.checks) {
            (BuildState::Installed { .. }, _) => "only the person installs an app".into(),
            (BuildState::Ready, None) => {
                format!("version {} was not checked yet. Run the checks first", build.version)
            }
            (BuildState::Ready, Some(Checks { problems, .. })) if !problems.is_empty() => {
                format!("the checks found problems: {}", problems.join("; "))
            }
            _ => return self.change(id, now_ms, |build| build.state = state),
        };
        Err(OsError::Invalid(problem))
    }

    /// Keeps the result of a check. Returns false when the code has changed since it began.
    pub fn take_report(
        &mut self,
        id: &str,
        version: u64,
        report: &Report,
        now_ms: u64,
    ) -> Result<bool, OsError> {
        if self.get(id).map_or(true, |project| project.build.version != version) {
            return Ok(false);
        }
        self.change(id, now_ms, |build| {
            let problems = report.problems.clone();
            if !problems.is_empty() && build.state == BuildState::Ready {
                build.state = BuildState::Stopped { why: "another check found problems".into() };
            }
            build.checks = Some(Checks { passed: report.passed, problems });
            if let Some(about) = &report.about {
                build.title = about.title.clone();
                build.icon = about.icon;
                build.capabilities = about.capabilities.clone();
            }
        })?;
        if let (Some(project), Some(about)) = (self.find_mut(id), &report.about) {
            project.view = Some(about.view.clone());
        }
        Ok(true)
    }

    pub fn remove(&mut self, id: &str) -> Result<(), OsError> {
        let failed = |error| OsError::File(format!("can't remove `{id}`: {error}"));
        let (from, trash) = (self.folder.join(&self.get(id)?.build.id), self.folder.join(TRASH));
        let to = trash.join(id);
        if to.exists() {
            fs::remove_dir_all(&to).map_err(failed)?;
        }
        fs::create_dir_all(&trash).and_then(|()| fs::rename(from, to)).map_err(failed)?;
        self.list.retain(|project| project.build.id != id);
        Ok(())
    }

    /// The folder of the practice files while the person tries the app.
    pub fn trial_folder(&self, id: &str) -> PathBuf {
        self.folder_of(id, "trial")
    }

    /// A folder for one check. Two of them can run at the same time.
    pub fn check_folder(&self, id: &str, number: u64) -> PathBuf {
        self.folder_of(id, "checks").join(number.to_string())
    }

    fn folder_of(&self, id: &str, what: &str) -> PathBuf {
        self.folder.join(id).join(what)
    }

    fn save(&self, build: &Build) -> Result<(), OsError> {
        let text = serde_json::to_string_pretty(build)?;
        Workspace::open(&self.folder.join(&build.id))?.write(RECORD, &text).map(drop)
    }

    fn put_first(&mut self, changed: Project) {
        self.list.retain(|project| project.build.id != changed.build.id);
        self.list.insert(0, changed);
    }
}

/// The files with code. An empty one is planned and not written yet.
fn parts_of(files: &Files) -> Vec<BuildPart> {
    let part = |(name, text): (&str, &str)| BuildPart {
        name: name.into(),
        lines: if text.trim().is_empty() { 0 } else { text.lines().count() },
    };
    parts(files).map(part).collect()
}

/// `None` when it is no build, or when something in it can't be read.
fn load(folder: &Path) -> Option<Project> {
    let id = folder.file_name()?.to_str().filter(|id| is_safe(id))?.to_string();
    let record = fs::read_to_string(folder.join(RECORD)).ok()?;
    let mut build = Build { id, ..serde_json::from_str(&record).ok()? };
    if build.state == BuildState::Working {
        build.state = BuildState::Stopped { why: "a restart interrupted this".into() };
    }
    let mut files = Files::new();
    read_files(&folder.join(CODE), "", &mut files).ok()?;
    // Left over from a check that the end of the program interrupted.
    let _ = fs::remove_dir_all(folder.join("checks"));
    Some(Project::new(build, files))
}

/// Links and hidden files are not followed or read: no build has them.
fn read_files(folder: &Path, start: &str, files: &mut Files) -> std::io::Result<()> {
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        let path = format!("{start}{}", entry.file_name().to_string_lossy());
        let kind = entry.file_type()?;
        if kind.is_dir() && !entry.file_name().to_string_lossy().starts_with('.') {
            read_files(&entry.path(), &format!("{path}/"), files)?;
        } else if kind.is_file() && check_path(&path).is_ok() {
            files.insert(path, fs::read_to_string(entry.path())?);
        }
    }
    Ok(())
}
