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
mod handle;
pub(crate) mod matters;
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
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use os_core::{
    AgentProgram, App, Browser, Calculator, Circle, CopiedFiles, Display, EventRecord, EventStore,
    Fetcher, FileFormat, FitCheck, Gauge, Invite, JoinDesktop, Language, Mail, Message, Notice,
    Online, OsError, OtherAgent, PackageReader, PaperReader, People, PictureReader, Printer,
    Reading, Secrets, Settings, Space, ThemeShelf, ToolResult,
};

use crate::branches::Branches;
use crate::builds::Projects;
use crate::callers::Callers;
use crate::desktop::{BAR_ID, KeptChanges, Shown, Windows, was_patched};
use crate::documents::Documents;
use crate::drawer::updates::Updates;
use crate::drawer::{Checks, Memory, Shelf};
use crate::effects::{Chats, Computing, Hands, Program, Workspace};
use crate::harness::Harness;
use crate::history::{History, Step};
use crate::jobs::{JobResult, Jobs};
use crate::marking::Marking;
use crate::origin::Marks;
use crate::people::Post;
use crate::permissions::is_personal;
use crate::question::{Grant, Question};
use crate::registry::Registry;
use crate::reviews::Reviews;
use crate::search::Search;
use crate::services::Links;
use crate::skills::{SkillShelf, Unpack};
use crate::spelling::Spelling;
use crate::visits::Visit;
use crate::wasm::programs::MakeApp;
pub(crate) use bus::RECENT_EVENTS;
pub use devices::DeviceWish;
use devices::Devices;
use matters::Matters;
use queue::Queued;
use schedule::Schedule;
pub use start::{Agents, AppFromSource, Connect, GoOnline, RuntimeConfig, now_ms};

/// How many timers one window can wait for, and how many go off in one tick.
pub(crate) const MAX_TIMERS: usize = 100;
/// Not everything that `Runtime::tick` looks at has a timer.
const LONGEST_SLEEP: Duration = Duration::from_millis(250);
/// About 60 pictures a second are enough for everything that moves.
const SHORTEST_SLEEP: Duration = Duration::from_millis(16);

/// What caused a message. The history needs this to know what belongs together. (Not to be confused with
/// [`crate::origin`], where foreign content came from.)
pub(crate) enum Cause {
    /// Somebody did something new. An agent did it for this run.
    Action(Option<String>),
    /// Somebody gave an app several things at once. Each of them is a message, and all are one step.
    Handed(Step),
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
    pub(crate) checks: Checks,
    pub(crate) reviews: Reviews,
    pub(crate) pictures: Option<PictureReader>,
    pub(crate) papers: Option<PaperReader>,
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
    /// The programs of others that can do a request.
    pub(crate) other_programs: Vec<AgentProgram>,
    /// How they were when somebody last looked.
    pub(crate) other_agents: Vec<OtherAgent>,

    /// The agents outside of SalmOS.
    pub(crate) callers: Callers,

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
    /// See [`Runtime::files_to_copy`].
    pub(crate) files_to_copy: Option<Vec<String>>,
    /// See [`Runtime::files_for_agent`].
    pub(crate) for_agent: Option<Vec<String>>,
    pub(crate) schedule: Schedule,
    pub(crate) matters: Matters,
    /// The workspaces, see [`crate::desktop`], and the id of the one on the screen.
    pub(crate) spaces: Vec<Space>,
    pub(crate) in_space: Option<String>,
    /// The open invitations to this desktop.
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
    pub(crate) skill_shelf: SkillShelf,
    /// Where other programs keep skills.
    pub(crate) skill_places: Vec<PathBuf>,
    pub(crate) unpack: Option<Unpack>,
    /// What the person keeps of an agent's changes to installed apps.
    pub(crate) kept_changes: KeptChanges,
    /// What the screens outline.
    pub(crate) shown: Shown,
    /// What agents did, see [`crate::marking`].
    pub(crate) marking: Marking,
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
        let message = self.for_part(message)?;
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
        let result = self.handle(message, Cause::Action(run));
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
                    self.enqueue(message, Cause::Timer);
                }
            }
            self.settle_and_show_errors();
        }
        self.follow_visits();
        self.run_due_tasks();
        self.wake_agent();
        self.end_quiet_visits();
        self.look_for_post();
        self.look_for_updates_daily();
        self.announce_history();
        self.take_reading();
        self.show_time();
        self.end_seen_notices();
        if let Err(error) = self.look_at_date() {
            self.show_error("", error.to_string());
        }
        self.drive_agent();
        self.version != version
    }

    /// How long whoever calls [`Runtime::tick`] can sleep now: until the next timer is due, but never for long,
    /// and never so short that an app without patience keeps the computer busy.
    pub fn time_to_tick(&self) -> Duration {
        let next = self.store.next_timer_ms().ok().flatten();
        let wait = next.map(|due| Duration::from_millis(due.saturating_sub((self.clock)())));
        wait.unwrap_or(LONGEST_SLEEP).clamp(SHORTEST_SLEEP, LONGEST_SLEEP)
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
