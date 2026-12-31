//! Trying an app that is not installed. It runs in a window like every other app of an agent, but it
//! lives in a [`super::room`]: whatever it does there touches no file, window or setting of the
//! person. So nothing of it is in the history, and a restart forgets it.
//!
//! There are two ways out of a window, and both end here. A command of the app goes through
//! [`Runtime::run_in_trial`], whoever caused it. A widget with an `os.` id would send its message in
//! the name of the person without a command, so a window that has one is not shown.

use os_core::{
    Actor, App, AppState, Capability, Command, Message, OsError, Source, TextStyle, UiNode, tr,
};
use serde_json::Value;

use super::Trial;
use super::code::{Files, in_parts, remembered};
use super::room::Room;
use crate::desktop::{check_view, text};
use crate::drawer::memory::recall;
use crate::effects::{Outcome, Request, files_changed};
use crate::origin::add_all;
use crate::permissions::{Access, Limits};
use crate::runtime::{Cause, Runtime};

/// Instead of the id of a build, for an app from somebody else.
const NO_BUILD: &str = "-";

impl Runtime {
    /// `os.try_build`: opens the app with fresh practice files. When it is open already, that window
    /// comes to the front with everything in it, and with the current code.
    pub(crate) fn try_build(&mut self, message: &Message) -> Result<(), OsError> {
        let id = text(message, "build")?;
        if let Some(window_id) = self.trial_of(id) {
            self.windows.focus(&window_id)?;
            return self.renew_trial(id);
        }
        let mut app = self.start_app(id)?;
        if let Some(data) = self.practice_memory(id)? {
            recall(app.as_mut(), &data)?;
        }
        let project = self.builds.get(id)?;
        let room = Room::fresh(&self.builds.trial_folder(id), &project.files)?;
        let code = project.code();
        // No installed app has a window with such a name.
        let window_id = self.open_window(&format!("trial-{id}"), app, Some(code));
        self.windows.find_mut(&window_id)?.trial = Some(Trial { build: id.into(), room });
        self.leave_space(&window_id);
        let build = &self.builds.get(id)?.build;
        let mut sources = build.foreign.clone();
        // It can have a copy of what the installed app remembers.
        add_all(
            &mut sources,
            build.replaces.iter().flat_map(|app| self.marks.of_app(app)).collect(),
        );
        self.mark_window(&window_id, &sources);
        // The next start has to know which timers belong to a trial, also after a crash.
        self.save_session()
    }

    /// The same for an app that is no build. There is one such window at a time, and its name in
    /// [`Trial::build`] is one that no build has.
    pub(crate) fn open_trial(
        &mut self,
        code: &str,
        data: Option<&Value>,
        sources: &[Source],
    ) -> Result<(), OsError> {
        let mut app = (self.from_source)("app", code)?;
        check_trial_view(&app.view(), "app", &app.capabilities())?;
        if let Some(data) = data {
            recall(app.as_mut(), data)?;
        }
        if let Some(window_id) = self.trial_of(NO_BUILD) {
            self.remove_window(&window_id)?;
        }
        let room = Room::fresh(&self.builds.trial_folder(NO_BUILD), &Files::new())?;
        let window_id = self.open_window("trial-app", app, Some(code.into()));
        self.windows.find_mut(&window_id)?.trial = Some(Trial { build: NO_BUILD.into(), room });
        self.mark_window(&window_id, sources);
        self.save_session()
    }

    /// What the app remembers when a trial starts: a copy of the person's data for a new version of an
    /// app that they use, and otherwise what the agent made up.
    fn practice_memory(&mut self, id: &str) -> Result<Option<Value>, OsError> {
        let project = self.builds.get(id)?;
        let made_up = remembered(&project.files).map_err(OsError::Invalid)?;
        let own = project.build.replaces.clone().map(|app| self.memory.read(&app)).transpose()?;
        Ok(own.flatten().or(made_up))
    }

    pub(crate) fn is_trial(&self, window_id: &str) -> bool {
        self.windows.get(window_id).is_some_and(|window| window.trial.is_some())
    }

    /// The window in which the person tries this build.
    pub(super) fn trial_of(&self, build: &str) -> Option<String> {
        let is_it = |trial: &Trial| trial.build == build;
        let mut windows = self.windows.iter();
        let window = windows.find(|window| window.trial.as_ref().is_some_and(is_it));
        window.map(|window| window.id.clone())
    }

    /// For what would change or keep the app of a window: a trial shows the code of its build, and
    /// that changes only there.
    pub(crate) fn refuse_trial(&self, window_id: &str) -> Result<(), OsError> {
        let trial = self.windows.get(window_id).and_then(|window| window.trial.as_ref());
        trial.map_or(Ok(()), |trial| {
            Err(OsError::Invalid(format!(
                "`{window_id}` is a trial of the build `{}`. Ask for a change of the build, or \
                 install it",
                trial.build
            )))
        })
    }

    /// Starts the current code of a build. The error names the file of the build and its line.
    fn start_app(&self, id: &str) -> Result<Box<dyn App>, OsError> {
        let project = self.builds.get(id)?;
        let app = (self.from_source)(id, &project.code()).map_err(|error| match error {
            OsError::Lua(text) => OsError::Lua(in_parts(&project.files, id, &text)),
            other => other,
        })?;
        check_trial_view(&app.view(), id, &app.capabilities())?;
        Ok(app)
    }

    /// Gives an open trial the current code. Its data and its files stay, unless the new code can't
    /// show the old data.
    pub(super) fn renew_trial(&mut self, build: &str) -> Result<(), OsError> {
        let Some(window_id) = self.trial_of(build) else { return Ok(()) };
        let code = Some(self.builds.get(build)?.code());
        let old = self.windows.find_mut(&window_id)?;
        if old.source == code {
            return Ok(());
        }
        let state = AppState { model: old.app.snapshot().model, patches: Vec::new() };
        let mut app = self.start_app(build)?;
        if app.restore(&state).is_err() || is_error(&app.view()) {
            app = self.start_app(build)?;
        }
        let window = self.windows.find_mut(&window_id)?;
        (window.app, window.source, window.error) = (app, code, None);
        self.windows.grow(&window_id);
        self.version += 1;
        self.trial_files_changed(&window_id);
        Ok(())
    }

    /// Runs a command of an app in its room. The app hears the result as on the desktop, and a
    /// problem is shown on its window.
    pub(crate) fn run_in_trial(&mut self, request: Request) {
        let Some(window) = self.windows.get(&request.window_id) else { return };
        let Some(trial) = &window.trial else { return };
        let limits = Limits::of(window.app.as_ref(), trial.room.workspace(), &request.command);
        // It reads only, and only from a website that the person saw before they began the trial.
        if let Command::Fetch { address } = &request.command
            && limits.from_site
        {
            let address = address.clone();
            return self.fetch(request, address);
        }
        // The room says whether it may, and has the files.
        let app = window.app.as_ref();
        if let Command::Compute { files, input } = &request.command
            && trial
                .room
                .allows(&Actor::Human, &request.window_id, &request.command, app, Access::Reads)
                .is_ok()
        {
            let (files, input) = (files.clone(), input.clone());
            return self.compute(request, &files, input);
        }
        let result = if stays_in_window(&request) {
            self.pass_on(&request)
        } else {
            trial.room.run(&request.window_id, &request.command, window.app.as_ref())
        };
        let has_new_files = result.as_ref().is_ok_and(|outcome| outcome.files_changed);
        // What would tell the history and the other windows ends here.
        let result = result.map(|outcome| Outcome {
            change: None,
            made_folder: None,
            files_changed: false,
            ..outcome
        });
        let window_id = request.window_id.clone();
        self.finish(request, result);
        if has_new_files {
            self.trial_files_changed(&window_id);
        }
    }

    fn trial_files_changed(&mut self, window_id: &str) {
        let wants_it =
            self.windows.get(window_id).is_some_and(|window| window.wants_files_changed());
        if wants_it && !self.will_refresh(window_id) {
            self.enqueue(files_changed(window_id), Cause::PartOf(None));
        }
    }
}

/// Messages and timers of an app for itself, what it tells the person, and its errors.
fn stays_in_window(Request { window_id, command, .. }: &Request) -> bool {
    match command {
        Command::Send { window_id: target, msg_type, .. } => {
            target.as_ref().is_none_or(|target| target == window_id) && !msg_type.starts_with("os.")
        }
        Command::Schedule { msg_type, .. } => !msg_type.starts_with("os."),
        Command::Notify { .. } | Command::Tell { .. } | Command::ReportError { .. } => true,
        _ => false,
    }
}

/// Like [`check_view`], and nothing in it may control the desktop, whatever the app may do later.
pub(crate) fn check_trial_view(
    view: &UiNode,
    window_id: &str,
    capabilities: &[Capability],
) -> Result<(), OsError> {
    check_view(view, window_id, capabilities, true)?;
    check_view(view, window_id, &[], true).map_err(|_| {
        OsError::Denied(
            tr("it has a widget that controls the desktop, and an app can't do that before it is \
             installed")
            .into(),
        )
    })
}

/// How a Lua app looks whose `view` failed.
pub(crate) fn is_error(view: &UiNode) -> bool {
    matches!(view.children()[..], [UiNode::Text { style: TextStyle::Error, .. }])
}
