//! What the agent needs to make an app: start a build, change its files, check them, and say how
//! far it is. None of this installs anything, and none of it is in the history.

// The agent uses these soon. Until then only the tests do.
#![cfg_attr(not(test), allow(dead_code))]

use os_core::{Build, BuildPart, BuildState, IconName, OsError};

use super::checks::{Report, check_app};
use super::code::{Files, MAIN};
use crate::jobs::JobResult;
use crate::runtime::Runtime;

impl Runtime {
    /// Starts a build and returns its id. With `replaces`, the id of an app in the drawer, it begins
    /// with the code of that app.
    pub(crate) fn start_build(
        &mut self,
        name: &str,
        goal: &str,
        replaces: Option<&str>,
    ) -> Result<String, OsError> {
        let mut build = Build {
            id: String::new(),
            title: name.trim().into(),
            icon: IconName::File,
            goal: goal.into(),
            state: BuildState::Working,
            parts: Vec::new(),
            checks: None,
            capabilities: Vec::new(),
            summary: String::new(),
            replaces: None,
            version: 1,
            run: None,
            at_ms: self.build_changes(),
        };
        let mut files = Files::new();
        if let Some(app) = replaces {
            let saved = self.drawer.apps().find(|saved| saved.info.id == app);
            let saved = saved.ok_or_else(|| {
                OsError::Invalid(format!("only an app in the drawer can be changed, not `{app}`"))
            })?;
            (build.icon, build.replaces) = (saved.info.icon, Some(app.into()));
            if build.title.is_empty() {
                build.title = saved.info.title.clone();
            }
            files.insert(MAIN.into(), self.drawer.code(app).unwrap_or_default().into());
        }
        self.builds.add(build, files)
    }

    /// Writes a file of a build that is being worked on.
    pub(crate) fn write_build_file(
        &mut self,
        build: &str,
        path: &str,
        text: &str,
    ) -> Result<(), OsError> {
        let now = self.build_changes();
        self.builds.write(build, path, text, now)
    }

    /// Puts `new` in the place of `old`, which must be in the file exactly once.
    pub(crate) fn edit_build_file(
        &mut self,
        build: &str,
        path: &str,
        old: &str,
        new: &str,
    ) -> Result<(), OsError> {
        let now = self.build_changes();
        self.builds.edit(build, path, (old, new), now)
    }

    pub(crate) fn delete_build_file(&mut self, build: &str, path: &str) -> Result<(), OsError> {
        let now = self.build_changes();
        self.builds.delete(build, path, now)
    }

    /// Shows the files with code that the agent wants to write. They have no lines yet.
    pub(crate) fn plan_build_parts(
        &mut self,
        build: &str,
        names: &[String],
    ) -> Result<(), OsError> {
        let now = self.build_changes();
        self.builds.change(build, now, |build| {
            build.parts.retain(|part| part.lines > 0);
            let is_new = |name: &&String| build.parts.iter().all(|part| part.name != **name);
            let planned = names.iter().filter(is_new);
            let planned = planned.map(|name| BuildPart { name: name.clone(), lines: 0 });
            let planned: Vec<BuildPart> = planned.collect();
            build.parts.extend(planned);
        })
    }

    /// Fails for `Ready` when the checks of the current version are missing or found something.
    pub(crate) fn set_build_state(
        &mut self,
        build: &str,
        state: BuildState,
    ) -> Result<(), OsError> {
        let now = self.build_changes();
        self.builds.set_state(build, state, now)
    }

    pub(crate) fn set_build_summary(&mut self, build: &str, summary: &str) -> Result<(), OsError> {
        let now = self.build_changes();
        self.builds.change(build, now, |build| build.summary = summary.into())
    }

    /// Which run of the agent works on it.
    pub(crate) fn set_build_run(
        &mut self,
        build: &str,
        run: Option<String>,
    ) -> Result<(), OsError> {
        let now = self.build_changes();
        self.builds.change(build, now, |build| build.run = run)
    }

    /// Runs the checks of the current version on a background thread, and returns that version. The
    /// result comes to [`Runtime::take_report`].
    pub(crate) fn check_build(&mut self, build: &str) -> Result<u64, OsError> {
        let project = self.builds.get(build)?;
        let (id, version, files) =
            (build.to_string(), project.build.version, project.files.clone());
        let number = self.next_id();
        let folder = self.builds.check_folder(build, number);
        let (fits, name) = (self.fits.clone(), id.clone());
        self.jobs.spawn(
            move || check_app(&name, &files, &folder, fits.as_ref()),
            move |report| {
                let crashed = |crash| Report { passed: 0, problems: vec![crash], about: None };
                let report = report.unwrap_or_else(crashed);
                JobResult::BuildChecked { build: id, version, report }
            },
        );
        Ok(version)
    }

    /// The time for a change of a build, which the screen shows.
    pub(super) fn build_changes(&mut self) -> u64 {
        self.version += 1;
        (self.clock)()
    }
}
