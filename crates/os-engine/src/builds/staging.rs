//! What the person does with a build: look at the code, install it, remove it. Trying it is in
//! `trial`. An app is only ever installed here, after a click of the person on the version that they
//! saw.

use os_core::{Build, BuildState, DiffKind, DiffLine, Message, OsError, tr, tr_with};
use serde_json::{Value, json};

use super::code::{SAMPLES, TASK, TESTS, parts};
use super::{Project, Report};
use crate::compare::{compare, line, shorten};
use crate::desktop::text;
use crate::drawer::{read, with_tags};
use crate::effects::Outcome;
use crate::runtime::Runtime;

/// The answer to [`os_core::Command::ReadBuild`].
pub(crate) const BUILD_READ: &str = "build_read";

impl Runtime {
    /// All builds, the one that changed last first.
    pub(crate) fn shown_builds(&self) -> Vec<Build> {
        self.builds.iter().map(|project| self.shown(project)).collect()
    }

    /// A build as it is now. Undo and the drawer change what is installed without a word to the
    /// builds, so the answer always comes from the drawer.
    fn shown(&self, project: &Project) -> Build {
        let mut build = project.build.clone();
        build.replaces = build.replaces.filter(|app| self.drawer.text(app).is_some());
        if build.state == BuildState::Ready
            && let Some(app) = self.drawer.with_code(&project.code())
        {
            build.state = BuildState::Installed { app: app.into() };
        }
        build
    }

    /// `os.install_build`: puts the app in the drawer, with exactly the code that was checked. That is
    /// one step in the history, and undo makes the build ready again.
    pub(crate) fn install_build(&mut self, message: &Message) -> Result<(), OsError> {
        let id = text(message, "build")?;
        let seen = message.payload["version"].as_u64();
        let seen = seen.ok_or_else(|| OsError::Invalid("the message needs `version`".into()))?;
        let project = self.builds.get(id)?;
        let (build, code) = (self.shown(project), project.code());
        let problem = match &build.state {
            BuildState::Ready if seen == build.version => None,
            BuildState::Ready => Some(tr_with(
                "this is version {number} by now, and you saw version {seen}. Look at it again first",
                &[("number", &build.version), ("seen", &seen)],
            )),
            BuildState::Working => Some(tr("the agent still works on it").into()),
            BuildState::Stopped { why } => {
                Some(tr_with("it is not finished: {why}", &[("why", &why)]))
            }
            BuildState::Installed { app } => {
                Some(tr_with("it is in the drawer already, as `{app}`", &[("app", &app)]))
            }
        };
        if let Some(problem) = problem {
            return Err(OsError::Invalid(tr_with(
                "{title} can't be installed. {problem}",
                &[("title", &build.title), ("problem", &problem)],
            )));
        }
        // After an undo the app gets its old name again, which nobody else can have meanwhile.
        let known = project.build.replaces.clone();
        let known = known.filter(|app| self.drawer.text(app).is_some() || self.drawer.is_free(app));
        let app = known.unwrap_or_else(|| self.free_app_id(id));
        let (title, may) = self.check_app(&app, &code)?;
        if (&may.capabilities, &may.services) != (&build.capabilities, &build.services) {
            return Err(OsError::Invalid(tr_with(
                "{title} can't be installed. It wants to be allowed other things than when it was \
                 checked",
                &[("title", &title)],
            )));
        }
        let tags = self.drawer.text(&app).map(|text| read(text).0).unwrap_or_default();
        let label = tr_with("Installed {title}", &[("title", &title)]);
        self.put_in_drawer(message, &app, Some(with_tags(&tags, &code)), label)?;
        self.mark_app(&app, &build.foreign);
        // Its data are for one window, and that has to be one of the new version.
        if let Some(old) = self.window_with_memory(&app) {
            self.close(&old, &message.actor.clone().into())?;
        }
        let now = self.build_changes();
        // The next version of this build takes the place of this one.
        self.builds.change(id, now, |build| build.replaces = Some(app))
    }

    /// `os.remove_build`: closes the trial and takes the build away. An app that came from it stays in
    /// the drawer.
    pub(crate) fn remove_build(&mut self, message: &Message) -> Result<(), OsError> {
        let id = text(message, "build")?;
        if self.builds.get(id)?.build.state == BuildState::Working {
            return Err(OsError::Invalid(
                tr("the agent still works on it. Stop the agent first").into(),
            ));
        }
        if let Some(window_id) = self.trial_of(id) {
            self.remove_window(&window_id)?;
        }
        self.build_changes();
        self.builds.remove(id)
    }

    /// Carries out [`os_core::Command::ReadBuild`].
    pub(crate) fn read_build(&self, id: &str) -> Result<Outcome, OsError> {
        let project = self.builds.get(id)?;
        let files = &project.files;
        let is_other =
            |path: &str| path == TESTS || path.starts_with(SAMPLES) || path.starts_with(TASK);
        let others = files.iter().filter(|(path, _)| is_other(path));
        // `samples/` comes before `tests.lua` in the alphabet, but the tests say more.
        let mut others: Vec<_> =
            others.map(|(path, text)| (path.as_str(), text.as_str())).collect();
        others.sort_by_key(|(path, _)| *path != TESTS);
        let file = |(name, text)| json!({ "name": name, "text": text });
        let files: Vec<Value> = parts(files).chain(others).map(file).collect();
        let (version, lines) = (project.build.version, self.lines_of(project));
        Ok(Outcome {
            msg_type: BUILD_READ,
            payload: json!({ "build": id, "version": version, "files": files, "lines": lines }),
            ..Outcome::default()
        })
    }

    /// The code as something new, or what is different from the app that it replaces. That app is
    /// one file, so then the parts are compared as one too.
    fn lines_of(&self, project: &Project) -> Vec<DiffLine> {
        let code = project.code();
        let old = project.build.replaces.as_ref().and_then(|app| self.drawer.code(app));
        shorten(match old.filter(|old| *old != code) {
            Some(old) => compare(old, &code),
            None => parts(&project.files)
                .flat_map(|(name, text)| {
                    let name = line(DiffKind::File, name.into());
                    std::iter::once(name).chain(compare("", text))
                })
                .collect(),
        })
    }

    /// The checks of a build are done. The report of an old version says nothing about the new one.
    /// When the new version starts, an open trial goes on with it.
    pub(crate) fn take_report(&mut self, build: &str, version: u64, report: Report) {
        let now = self.build_changes();
        let taken = self.builds.take_report(build, version, &report, now);
        let result = match taken {
            Ok(true) if report.about.is_some() => self.renew_trial(build),
            other => other.map(drop),
        };
        if let Err(error) = result {
            let window_id = self.trial_of(build).unwrap_or_default();
            self.show_error(&window_id, error.to_string());
        }
    }
}
