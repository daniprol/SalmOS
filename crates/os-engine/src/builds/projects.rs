//! The builds, and everything that can happen to their files and their state. How they are kept is in
//! [`super::on_disk`].

use std::fs;
use std::path::PathBuf;

use os_core::{Build, BuildPart, BuildState, Checks, OsError, UiNode};

use super::Report;
use super::code::{Files, one_file, parts};
use super::on_disk::{CHECKS, CODE, RECORD, TRASH, TRIAL, load};
use super::paths::{check_any_path, check_limits, check_path, replace_once};
use crate::drawer::{MAX_ID, read, slug};
use crate::effects::{Workspace, are_ordinary};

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
    pub fn new(build: Build, files: Files) -> Self {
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

    /// Adds a build under an id that no other build has or had. The conversation about a removed one,
    /// or a check of it that still runs, says nothing about the new one.
    pub fn add(&mut self, build: Build, files: Files) -> Result<String, OsError> {
        let name = slug(&build.title, MAX_ID);
        let numbered = (2..).map(|number| format!("{name}-{number}"));
        let is_new = |folder: PathBuf| folder.symlink_metadata().is_err();
        let is_free = |id: &String| {
            let is_unused =
                is_new(self.folder.join(id)) && is_new(self.folder.join(TRASH).join(id));
            is_unused && are_ordinary(id)
        };
        let id = std::iter::once(name.clone()).chain(numbered).find(is_free).unwrap_or(name);
        let build = Build { id: id.clone(), parts: parts_of(&files), ..build };
        self.save(&build)?;
        let folder = Workspace::without_shell(&self.folder_of(&id, CODE))?;
        for (path, text) in &files {
            folder.write(path, text)?;
        }
        self.list.insert(0, Project::new(build, files));
        Ok(id)
    }

    /// Puts files into a build before anybody works on it. They can also be those of a task.
    pub fn give(&mut self, id: &str, given: &Files, now_ms: u64) -> Result<(), OsError> {
        let mut files = self.get(id)?.files.clone();
        let given = given.iter().map(|(path, text)| (path.clone(), text.replace("\r\n", "\n")));
        let given: Files = given.collect();
        for (path, text) in &given {
            check_any_path(path)?;
            files.insert(path.clone(), text.clone());
            check_limits(&files, path)?;
        }
        self.change_code(id, files, now_ms, |folder| {
            given.iter().try_for_each(|(path, text)| folder.write(path, text).map(drop))
        })
    }

    /// Writes a file, a new one or all of an old one.
    pub fn write(&mut self, id: &str, path: &str, text: &str, now_ms: u64) -> Result<(), OsError> {
        check_path(path)?;
        let text = text.replace("\r\n", "\n");
        let mut files = self.get(id)?.files.clone();
        files.insert(path.into(), text.clone());
        check_limits(&files, path)?;
        self.change_code(id, files, now_ms, |folder| folder.write(path, &text).map(drop))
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
        check_path(path)?;
        let mut files = project.files.clone();
        files.remove(path);
        self.change_code(id, files, now_ms, |folder| {
            match folder.existing(path).and_then(|_| folder.inside(path)) {
                Ok(file) => fs::remove_file(file).map_err(|error| OsError::File(error.to_string())),
                // Somebody else removed it already.
                Err(_) => Ok(()),
            }
        })
    }

    /// The agent has read or changed this file, so it sees its text from now on.
    pub fn use_file(&mut self, id: &str, path: &str) {
        if let Some(project) = self.find_mut(id) {
            project.used.retain(|used| used != path);
            project.used.push(path.into());
        }
    }

    /// The agent wanted to end too early, or has a new request and has to try again.
    pub fn set_refused(&mut self, id: &str, is_refused: bool) {
        if let Some(project) = self.find_mut(id) {
            project.refused = is_refused.then_some(project.build.version);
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
        store(&Workspace::without_shell(&self.folder_of(id, CODE))?)?;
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
            (BuildState::Ready, Some(_)) => {
                return self.change(id, now_ms, |build| {
                    (build.state, build.finished) = (BuildState::Ready, Some(build.version));
                });
            }
            (BuildState::Stopped { why }, _) => {
                let state = after_work(build, why);
                return self.change(id, now_ms, |build| build.state = state);
            }
            (BuildState::Working, _) => {
                return self.change(id, now_ms, |build| build.state = state);
            }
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
            let same_as_task = report.same_as_task.clone();
            build.checks = Some(Checks { passed: report.passed, problems, same_as_task });
            if let Some(about) = &report.about {
                build.title = about.title.clone();
                build.icon = about.icon;
                build.set_may(about.may.clone());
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
        let moved = fs::create_dir_all(&trash).and_then(|()| fs::rename(from, trash.join(id)));
        moved.map_err(failed)?;
        self.list.retain(|project| project.build.id != id);
        Ok(())
    }

    /// The folder of the practice files while the person tries the app.
    pub fn trial_folder(&self, id: &str) -> PathBuf {
        self.folder_of(id, TRIAL)
    }

    /// A folder for one check. Two of them can run at the same time.
    pub fn check_folder(&self, id: &str, number: u64) -> PathBuf {
        self.folder_of(id, CHECKS).join(number.to_string())
    }

    /// The same for a change that is tried before the person sees it. It belongs to no build.
    pub fn rehearsal_folder(&self, number: u64) -> PathBuf {
        self.check_folder(TRASH, number)
    }

    fn folder_of(&self, id: &str, what: &str) -> PathBuf {
        self.folder.join(id).join(what)
    }

    fn save(&self, build: &Build) -> Result<(), OsError> {
        let text = serde_json::to_string_pretty(build)?;
        Workspace::without_shell(&self.folder.join(&build.id))?.write(RECORD, &text).map(drop)
    }

    fn put_first(&mut self, changed: Project) {
        self.list.retain(|project| project.build.id != changed.build.id);
        self.list.insert(0, changed);
    }
}

/// The state of a build when nobody works on it any more. The version that was ready before still is.
pub fn after_work(build: &Build, why: &str) -> BuildState {
    let is_fine = build.checks.as_ref().is_some_and(|checks| checks.problems.is_empty());
    if is_fine && build.finished == Some(build.version) {
        return BuildState::Ready;
    }
    BuildState::Stopped { why: why.into() }
}

/// The files with code. An empty one is planned and not written yet.
fn parts_of(files: &Files) -> Vec<BuildPart> {
    let part = |(name, text): (&str, &str)| BuildPart {
        name: name.into(),
        lines: if text.trim().is_empty() { 0 } else { text.lines().count() },
    };
    parts(files).map(part).collect()
}
