//! The Elm loop. Everything that happens goes through [`Runtime::dispatch`]:
//!
//! 1. The message goes on the event bus, so it is never lost.
//! 2. `os.` messages go to [`crate::desktop`], all others to the app's `update`.
//! 3. If the app changed, the change goes into [`crate::history`].
//! 4. The commands that `update` returned go through the gate in [`crate::permissions`] and
//!    then to [`crate::effects`]. Their results are new messages, so this starts again at 1.
//!
//! Timers and finished background jobs come in through [`Runtime::tick`].

mod activity;
mod agent_api;
mod bus;
mod clipboard;
pub(crate) mod devices;
mod moving;
mod private;
mod queue;
pub(crate) mod schedule;
pub(crate) mod screens;
mod settings;
mod sharing;
pub(crate) mod shortcuts;
pub(crate) mod sizes;
mod start;
#[cfg(test)]
pub(crate) mod test_app;
#[cfg(test)]
mod tests;
mod typing;

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::sync::Arc;
use std::time::{Duration, Instant};

use os_core::{
    Actor, App, AppState, Browser, Calculator, Circle, CopiedFiles, Display, EventRecord,
    EventStore, Fetcher, FileFormat, FitCheck, Gauge, Invite, JoinDesktop, Language, Mail, Message,
    Notice, Online, OsError, PackageReader, People, PictureReader, Printer, Reading, Secrets,
    Settings, Space, ThemeShelf, ToolResult, tr_with,
};

use crate::branches::Branches;
use crate::builds::Projects;
use crate::desktop::{BAR_ID, Windows, was_patched};
use crate::documents::Documents;
use crate::drawer::updates::Updates;
use crate::drawer::{Memory, Shelf};
use crate::effects::{Chats, Computing, Hands, Program, Request, UNLOGGED, Workspace};
use crate::harness::Harness;
use crate::history::{Author, History, Step};
use crate::jobs::{JobResult, Jobs};
use crate::origin::Marks;
use crate::people::Post;
use crate::permissions::is_personal;
use crate::question::{Grant, Question};
use crate::registry::Registry;
use crate::search::Search;
use crate::services::Links;
use crate::spelling::Spelling;
use crate::visits::Visit;
use crate::wall::crashed;
use crate::wasm::programs::MakeApp;
pub(crate) use bus::RECENT_EVENTS;
use bus::take_pixels;
pub(crate) use clipboard::COPIED;
pub use devices::DeviceWish;
use devices::Devices;
use queue::Queued;
use schedule::Schedule;
pub use start::{Agents, AppFromSource, Connect, GoOnline, RuntimeConfig, now_ms};

/// How many timers one window can wait for, and how many go off in one tick.
pub(crate) const MAX_TIMERS: usize = 100;

/// Where a message comes from. The history needs this to know what belongs together.
pub(crate) enum Origin {
    /// Somebody did something new. An agent did it for this run.
    Action(Option<String>),
    /// A timer went off, or an app did something because of one.
    Timer,
    /// The result of a command. `None` when the OS itself started it, for example to refresh a
    /// list of files. No person wants to undo that, so it is not in the history.
    PartOf(Option<Step>),
}

/// The running OS.
pub struct Runtime {
    pub(crate) store: Box<dyn EventStore>,
    pub(crate) workspace: Workspace,
    pub(crate) registry: Registry,
    pub(crate) from_source: MakeApp,
    pub(crate) themes: Vec<(String, String)>,
    pub(crate) clock: Box<dyn Fn() -> u64>,
    pub(crate) browser: Option<Browser>,
    pub(crate) theme_shelf: Option<ThemeShelf>,
    pub(crate) package_reader: Option<PackageReader>,
    pub(crate) fetcher: Option<Fetcher>,
    pub(crate) updates: Updates,
    pub(crate) pictures: Option<PictureReader>,
    pub(crate) calculator: Option<Calculator>,
    pub(crate) printer: Option<Printer>,
    pub(crate) formats: Vec<FileFormat>,
    pub(crate) spelling: Spelling,
    pub(crate) secrets: Option<Secrets>,
    pub(crate) links: Links,
    pub(crate) mail: Option<Mail>,
    pub(crate) chats: Chats,
    pub(crate) go_online: Option<GoOnline>,
    /// The way to the server, if the settings name one.
    pub(crate) online: Option<Online>,
    pub(crate) circle: Circle,
    pub(crate) post: Post,
    gauge: Option<Gauge>,
    pub(crate) agents: Option<Agents>,

    pub(crate) theme: String,
    pub(crate) settings: Settings,
    /// The screen that the desktop is on.
    pub(crate) display: Display,
    /// What this thread spoke when SalmOS started.
    pub(crate) computer_language: Language,
    /// What the person copied last, and when. Never stored.
    pub(crate) copied: Option<(u64, String)>,
    /// The files that the person copied or cut. Never stored.
    pub(crate) copied_files: CopiedFiles,
    /// How many copies of the person are being made now.
    pub(crate) copying: usize,
    /// What an app wants on the clipboard, see [`Runtime::text_to_copy`].
    pub(crate) to_copy: Option<String>,
    pub(crate) schedule: Schedule,
    /// The open invitations to this desktop.
    /// The workspaces, see [`crate::desktop`], and the id of the one on the screen.
    pub(crate) spaces: Vec<Space>,
    pub(crate) in_space: Option<String>,
    pub(crate) invites: Vec<Invite>,
    /// The person's other computers.
    pub(crate) devices: Devices,
    pub(crate) guests: People,
    /// Goes to somebody else's desktop. `None` where there is no network.
    pub(crate) join: Option<JoinDesktop>,
    pub(crate) visits: Vec<Visit>,
    /// Whoever gets the link of an invitation, once it has one.
    pub(crate) wanted_links: Vec<sharing::WantedLink>,
    /// The name of the person on this computer.
    person: String,
    pub(crate) marks: Marks,
    /// The private files that the person opened, with the window. Its app may read them again.
    pub(crate) opened_private: BTreeSet<(String, String)>,
    pub(crate) documents: Documents,
    pub(crate) windows: Windows,
    /// What apps told the person, oldest first. Never stored.
    pub(crate) notices: Vec<Notice>,
    /// The app that draws the taskbar. It gets messages, but has no window.
    pub(crate) bar: Option<Box<dyn App>>,
    pub(crate) history: History,
    /// The latest events, oldest first.
    pub(crate) events: VecDeque<EventRecord>,

    /// What a timer in the store says to a private app, by its id.
    timer_words: BTreeMap<u64, Message>,

    queue: VecDeque<Queued>,
    /// The `depth` of the message that is being handled.
    depth: usize,
    pub(crate) jobs: Jobs,
    /// Commands that wait for a person. Only the first one is on the screen.
    pub(crate) questions: VecDeque<Question>,
    /// The windows whose question got a no. They can't ask again until the person uses them.
    pub(crate) refused: BTreeSet<String>,
    /// What windows may do without asking again.
    pub(crate) grants: Vec<Grant>,
    pub(crate) harness: Harness,
    pub(crate) search: Search,
    pub(crate) drawer: Shelf,
    pub(crate) memory: Memory,
    pub(crate) builds: Projects,
    pub(crate) branches: Branches,
    pub(crate) fits: Option<FitCheck>,
    /// The steps that have a command on a background thread, once for each command.
    pub(crate) running: Vec<u64>,
    /// Whether this computer can confine the commands that the person did not write.
    pub(crate) confines: bool,
    /// The shell commands that run now.
    pub(crate) programs: Vec<Program>,
    /// What apps in WebAssembly work on now.
    pub(crate) computing: Vec<Computing>,
    pub(crate) hands: Hands,
    /// How busy the computer was, oldest first.
    pub(crate) readings: VecDeque<Reading>,
    next_reading_ms: u64,
    /// The last second for which the app Agents was drawn.
    shown_second: u64,
    /// The results of the commands that agents asked for, by ticket.
    pub(crate) results: VecDeque<(u64, ToolResult)>,

    pub(crate) version: u64,
    /// The version that the apps last saw through `observe`.
    pub(crate) observed_version: u64,
    last_id: u64,
}

impl Runtime {
    /// The single entrance: makes one message happen, with everything that follows from it.
    ///
    /// The result is about this message. Problems further down the chain appear as an error on
    /// the window they belong to.
    pub fn dispatch(&mut self, message: Message) -> Result<(), OsError> {
        let uses_the_app = !message.msg_type.starts_with("os.") || is_personal(&message.msg_type);
        if message.actor.is_owner() && uses_the_app {
            self.refused.remove(&message.window_id);
        }
        // A document is saved when its person does something else.
        if !matches!(message.msg_type.as_str(), "os.edit" | "os.look") {
            self.save_documents();
        }
        let result = self.perform(message, None);
        self.drive_agent();
        result
    }

    /// [`Runtime::dispatch`] for somebody at a screen, here or at another computer. A message that makes no sense
    /// at this moment, such as an undo with an empty history, does nothing. Real problems are shown on the window.
    pub fn act(&mut self, message: Message) {
        let window_id = message.window_id.clone();
        match self.dispatch(message) {
            Ok(()) | Err(OsError::Invalid(_) | OsError::UnknownWindow(_)) => {}
            Err(error) => self.show_error(&window_id, error.to_string()),
        }
    }

    /// [`Runtime::dispatch`] for the agent itself, which goes on when the message is done. `run` is
    /// what it does this for.
    pub(crate) fn perform(&mut self, message: Message, run: Option<String>) -> Result<(), OsError> {
        let result = self.handle(message, Origin::Action(run));
        let settled = self.settle();
        self.follow_visits();
        result.and(settled)
    }

    /// Sets a function that is called from a background thread when a job is done, so that a
    /// program that sleeps knows when to call [`Runtime::tick`].
    pub fn on_wake(&mut self, wake: Box<dyn Fn() + Send + Sync>) {
        self.jobs.set_wake(Arc::from(wake));
    }

    /// Delivers the timers that are due and the results of finished background jobs. Never
    /// waits. Returns whether anything happened.
    pub fn tick(&mut self) -> bool {
        let version = self.version;
        let mut has_news = false;
        while let Some(job) = self.jobs.finished() {
            let is_news = matches!(job, JobResult::News { .. });
            self.finish_job(job);
            if !is_news {
                self.settle_and_show_errors();
            }
            has_news |= is_news;
        }
        // Many can come at once, for example after a night without network.
        if has_news {
            self.settle_and_show_errors();
        }
        self.save_documents_soon();
        // All timers share one limit for what follows from them.
        let due = self.store.take_due_timers((self.clock)(), MAX_TIMERS).unwrap_or_default();
        if !due.is_empty() {
            for timer in due {
                if let Some(message) = self.timer_message(timer.id, timer.message) {
                    self.enqueue(message, Origin::Timer);
                }
            }
            self.settle_and_show_errors();
        }
        self.follow_visits();
        self.run_due_tasks();
        self.look_for_post();
        self.look_for_updates_daily();
        self.announce_history();
        self.take_reading();
        self.show_time();
        self.end_old_hints();
        self.end_seen_notices();
        if let Err(error) = self.look_at_date() {
            self.show_error("", error.to_string());
        }
        self.drive_agent();
        self.version != version
    }

    /// Works until no background job is left. Returns false when that takes longer than
    /// `timeout`. For tests and the headless mode.
    pub fn run_until_idle(&mut self, timeout: Duration) -> bool {
        self.run_until(timeout, |os| os.jobs.pending() == 0)
    }

    /// Works until `is_done` says so. Returns false when that takes longer than `timeout`, or can't
    /// happen anymore because no background job is left.
    pub fn run_until(
        &mut self,
        timeout: Duration,
        mut is_done: impl FnMut(&mut Runtime) -> bool,
    ) -> bool {
        let deadline = Instant::now() + timeout;
        self.tick();
        while !is_done(self) {
            let time_left = deadline.saturating_duration_since(Instant::now());
            if self.jobs.pending() == 0 {
                return false;
            }
            let Some(job) = self.jobs.wait(time_left) else {
                return false;
            };
            self.finish_job(job);
            self.settle_and_show_errors();
            self.tick();
        }
        true
    }

    /// Something outside of the OS may have changed a file in the workspace.
    pub fn files_changed(&mut self) {
        self.announce_changed_files();
        self.settle_and_show_errors();
    }

    /// Grows with everything that could change the screen. The same number means that there is
    /// nothing to draw.
    pub fn version(&self) -> u64 {
        self.version
    }

    /// The app in a window or in the taskbar, for example to read its model.
    pub fn app(&self, window_id: &str) -> Option<&dyn App> {
        if window_id == BAR_ID {
            return self.bar.as_deref();
        }
        self.windows.get(window_id).map(|window| window.app.as_ref())
    }

    pub(crate) fn app_mut(&mut self, window_id: &str) -> Result<&mut Box<dyn App>, OsError> {
        let app = if window_id == BAR_ID {
            self.bar.as_mut()
        } else {
            self.windows.get_mut(window_id).map(|window| &mut window.app)
        };
        app.ok_or_else(|| OsError::UnknownWindow(window_id.into()))
    }

    /// True when an agent wrote the app or a part of it. Then a click doesn't prove that the
    /// person agrees with what the code does.
    pub(crate) fn runs_agent_code(&self, window_id: &str) -> bool {
        match self.windows.get(window_id) {
            Some(window) => window.runs_agent_code() || self.has_own_view(window_id),
            None => self.app(window_id).is_some_and(was_patched),
        }
    }

    /// The memory of the OS, where the harness also keeps its journal.
    pub fn store(&mut self) -> &mut dyn EventStore {
        self.store.as_mut()
    }

    /// Makes one message happen. What follows from it waits in the queue.
    fn handle(&mut self, mut message: Message, origin: Origin) -> Result<(), OsError> {
        match message.msg_type.as_str() {
            "os.type" => return self.type_in_program(&message),
            "os.touch" => return self.touch_page(&message),
            settings::SECRET => return self.keep_secret(message),
            _ => {}
        }
        self.follow_main(&message.window_id);
        self.merge_typing(&mut message);
        if !message.msg_type.starts_with("os.") {
            message.window_id = self.who_hears(&message.window_id);
        }
        let picture = take_pixels(&mut message);
        let is_logged = message.msg_type != "os.look"
            && (message.actor != Actor::System || !UNLOGGED.contains(&&*message.msg_type));
        let is_private = self.is_private_window(&message.window_id);
        let event = match is_logged {
            true => self.log_without_words(message)?,
            false => self.unlogged(message),
        };
        let message = &event.message;
        if message.msg_type.starts_with("os.") {
            let run = match origin {
                Origin::Action(run) => run,
                Origin::PartOf(step) => step.and_then(|step| step.run),
                Origin::Timer => None,
            };
            return self.handle_os_message(message, run);
        }
        let is_action = matches!(origin, Origin::Action(_));
        // Whatever happens in a trial is not in the history, and can't end the undone future.
        let is_trial = self.is_trial(&message.window_id);
        if is_action && !is_trial {
            self.check_moment(&message.actor)?;
        }
        // Before the app has it: another agent can look at the window while a question is open.
        let run = if let Origin::Action(run) = &origin { run.as_deref() } else { None };
        self.mark_written(message, run);
        let code_was_patched = self.runs_agent_code(&message.window_id);
        let title = self.app(&message.window_id).map_or("", |app| app.title());
        let step = match origin {
            Origin::Action(run) => {
                let by = Author { actor: message.actor.clone(), run };
                let why = self.why(&by);
                Some(Step { why, run: by.run, ..Step::new(&event, title, false) })
            }
            Origin::Timer => Some(self.history.timer_step(&event, title)),
            Origin::PartOf(step) => step,
        };
        // The model is in the main window, also when a second view with code of its own hears the message.
        let keeper = self.main_of(&message.window_id).unwrap_or(message.window_id.clone());
        let before = self.app_mut(&keeper)?.snapshot();
        let app = self.app_mut(&message.window_id)?;
        let capabilities = app.capabilities();
        let mut received = message.clone();
        if let Some(pixels) = picture {
            received.payload["picture"]["pixels"] = pixels;
        }
        let commands = app.update(received);
        if let Some(reason) = app.crash() {
            return self.forget_crash(&message.window_id, &keeper, &before, &reason);
        }
        self.give_to_main(&message.window_id)?;
        let after = self.app_mut(&keeper)?.snapshot();
        let changed = before != after;

        if let Some(step) = &step
            && changed
            && self.app(&keeper).is_some_and(|app| app.undoes_model())
            && message.window_id != BAR_ID
            && !is_trial
        {
            self.history.record_app(self.store.as_mut(), &event, &keeper, step, before, after)?;
        }
        if changed {
            self.windows.grow(&keeper);
        }
        if is_action {
            if !matches!(message.actor, Actor::Agent(_))
                && let Some(window) = self.windows.get_mut(&message.window_id)
            {
                window.closes_for = None;
            }
            if changed {
                self.set_hint(&message.window_id, None);
            }
            if !is_trial && !is_private {
                self.notice(&event);
            }
        }
        for command in commands {
            let request = Request {
                actor: message.actor.clone(),
                window_id: message.window_id.clone(),
                command,
                code_was_patched,
                step: step.clone(),
                ticket: None,
            };
            self.submit(request, &capabilities);
        }
        self.close_when_saved(&message.window_id)
    }

    /// The code of the app crashed at a message. Then that message never happened: the app goes on as it was
    /// before.
    fn forget_crash(
        &mut self,
        window_id: &str,
        keeper: &str,
        before: &AppState,
        reason: &str,
    ) -> Result<(), OsError> {
        self.app_mut(window_id)?.restore(before)?;
        if window_id != keeper {
            self.app_mut(keeper)?.restore(before)?;
        }
        let error = tr_with(
            "The app made a mistake, so that step didn't happen: {reason}",
            &[("reason", &reason)],
        );
        self.set_error(window_id, Some(error));
        Err(OsError::Invalid(crashed(reason)))
    }

    /// Whether something that followed from this event still runs or waits for a person.
    pub(crate) fn is_open(&self, seq: u64) -> bool {
        self.running.contains(&seq) || self.questions.iter().any(|it| it.request.belongs_to(seq))
    }

    /// A number for a question or a ticket that was not used before.
    pub(crate) fn next_id(&mut self) -> u64 {
        self.last_id += 1;
        self.last_id
    }
}
