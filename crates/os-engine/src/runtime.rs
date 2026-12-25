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
mod clipboard;
mod queue;
pub(crate) mod schedule;
mod settings;
#[cfg(test)]
pub(crate) mod test_app;
#[cfg(test)]
mod tests;

use std::collections::{BTreeSet, VecDeque};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use os_core::{
    Actor, AgentSettings, App, Brain, Browser, EventRecord, EventStore, FitCheck, Gauge, Message,
    OsError, PictureReader, Provider, Reading, Secrets, Settings, ToolResult,
};
use serde_json::Value;

use crate::builds::Projects;
use crate::desktop::{BAR_ID, Windows, was_patched};
use crate::drawer::Shelf;
use crate::effects::{Program, Request, UNLOGGED, Workspace};
use crate::harness::Harness;
use crate::history::{History, Step};
use crate::jobs::Jobs;
use crate::permissions::is_personal;
use crate::question::{Grant, Question};
use crate::registry::Registry;
use crate::search::Search;
pub(crate) use clipboard::COPIED;
use queue::Queued;
use schedule::Schedule;

/// How many timers one window can wait for, and how many go off in one tick.
pub(crate) const MAX_TIMERS: usize = 100;
/// How many events the store keeps. Each can hold a whole text, so older ones are forgotten at
/// every start and after `FORGET_EVERY` new ones.
const KEPT_EVENTS: usize = 2000;
const FORGET_EVERY: u64 = 500;
/// How many events system apps such as the history can see.
pub(crate) const RECENT_EVENTS: usize = 100;

/// Makes an app from its id and source code.
pub type AppFromSource = fn(&str, &str) -> Result<Box<dyn App>, OsError>;

/// Everything the runtime needs from outside.
pub struct RuntimeConfig {
    pub store: Box<dyn EventStore>,
    /// The folder that apps and agents can read and write.
    pub workspace: PathBuf,
    pub registry: Registry,
    /// Starts apps that agents wrote, normally `LuaApp::load`.
    pub from_source: AppFromSource,
    /// The folder with the apps in the drawer. It must be outside of the workspace.
    pub drawer: PathBuf,
    /// The folder with the apps that agents are making. It must be outside of the workspace too.
    pub builds: PathBuf,
    /// `(id, name)` of every theme.
    pub themes: Vec<(String, String)>,
    /// Milliseconds since 1970.
    pub clock: Box<dyn Fn() -> u64>,
    /// The AI. Without one, the agent box only says that it is missing.
    pub brain: Option<Box<dyn Brain>>,
    /// Lets the person choose the AI in the settings. It takes the place of `brain`.
    pub agents: Option<Agents>,
    /// Whether the brain may look at what the person does, to offer suggestions.
    pub ambient: bool,
    /// Reads web pages for the Browser app.
    pub browser: Option<Browser>,
    /// Opens photos and PDFs.
    pub pictures: Option<PictureReader>,
    /// Keeps the keys that the person enters.
    pub secrets: Option<Secrets>,
    /// Finds what doesn't fit into the window of an app.
    pub fits: Option<FitCheck>,
    /// Measures how busy the computer is.
    pub gauge: Option<Gauge>,
}

/// The agents that a person can choose.
pub struct Agents {
    pub providers: Vec<Provider>,
    pub connect: Connect,
}

/// Makes the agent that the settings describe. `None` when they don't name one, or when a key or
/// an address is missing. Must not wait for anything.
pub type Connect = Box<dyn Fn(&AgentSettings) -> Option<Box<dyn Brain>>>;

/// Where a message comes from. The history needs this to know what belongs together.
pub(crate) enum Origin {
    /// Somebody did something new.
    Action,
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
    pub(crate) from_source: AppFromSource,
    pub(crate) themes: Vec<(String, String)>,
    pub(crate) clock: Box<dyn Fn() -> u64>,
    pub(crate) browser: Option<Browser>,
    pub(crate) pictures: Option<PictureReader>,
    pub(crate) secrets: Option<Secrets>,
    gauge: Option<Gauge>,
    pub(crate) agents: Option<Agents>,

    pub(crate) theme: String,
    pub(crate) settings: Settings,
    /// What the person copied last, and when. Never stored.
    pub(crate) copied: Option<(u64, String)>,
    pub(crate) schedule: Schedule,
    pub(crate) windows: Windows,
    /// The app that draws the taskbar. It gets messages, but has no window.
    pub(crate) bar: Option<Box<dyn App>>,
    pub(crate) history: History,
    /// The latest events, oldest first.
    pub(crate) events: VecDeque<EventRecord>,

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
    pub(crate) builds: Projects,
    pub(crate) fits: Option<FitCheck>,
    /// The steps that have a command on a background thread, once for each command.
    pub(crate) running: Vec<u64>,
    /// The shell commands that run now.
    pub(crate) programs: Vec<Program>,
    /// How busy the computer was, oldest first.
    pub(crate) readings: VecDeque<Reading>,
    next_reading_ms: u64,
    /// The results of the commands that agents asked for, by ticket.
    pub(crate) results: VecDeque<(u64, ToolResult)>,

    pub(crate) version: u64,
    /// The version that the apps last saw through `observe`.
    pub(crate) observed_version: u64,
    last_id: u64,
}

impl Runtime {
    /// Starts the OS and brings back the last session: windows, theme and history.
    pub fn new(config: RuntimeConfig) -> Result<Runtime, OsError> {
        let history = History::load(config.store.as_ref(), None)?;
        let mut runtime = Runtime {
            workspace: Workspace::open(&config.workspace)?,
            bar: config.registry.open(BAR_ID).ok(),
            store: config.store,
            registry: config.registry,
            from_source: config.from_source,
            themes: config.themes,
            clock: config.clock,
            browser: config.browser,
            pictures: config.pictures,
            secrets: config.secrets,
            gauge: config.gauge,
            readings: VecDeque::new(),
            next_reading_ms: 0,
            agents: config.agents,
            theme: String::new(),
            settings: Settings::default(),
            copied: None,
            schedule: Schedule::default(),
            windows: Windows::default(),
            history,
            events: VecDeque::new(),
            queue: VecDeque::new(),
            depth: 0,
            jobs: Jobs::default(),
            questions: VecDeque::new(),
            refused: BTreeSet::new(),
            grants: Vec::new(),
            harness: Harness::new(config.brain, config.ambient),
            search: Search::default(),
            drawer: Shelf::open(config.drawer, config.from_source),
            builds: Projects::open(config.builds),
            fits: config.fits,
            running: Vec::new(),
            programs: Vec::new(),
            results: VecDeque::new(),
            version: 1,
            observed_version: 0,
            last_id: 0,
        };
        runtime.store.keep_events(KEPT_EVENTS)?;
        runtime.load_settings()?;
        runtime.load_schedule()?;
        runtime.load_pause()?;
        runtime.connect_agent();
        runtime.look_at_date()?;
        runtime.restore_session()?;
        runtime.close_interrupted_tasks()?;
        runtime.announce_changed_files();
        // Whatever an app does wrong here, the person must get their desktop back.
        runtime.settle_and_show_errors();
        Ok(runtime)
    }

    /// The single entrance: makes one message happen, with everything that follows from it.
    ///
    /// The result is about this message. Problems further down the chain appear as an error on
    /// the window they belong to.
    pub fn dispatch(&mut self, message: Message) -> Result<(), OsError> {
        let uses_the_app = !message.msg_type.starts_with("os.") || is_personal(&message.msg_type);
        if message.actor == Actor::Human && uses_the_app {
            self.refused.remove(&message.window_id);
        }
        let result = self.perform(message);
        self.drive_agent();
        result
    }

    /// [`Runtime::dispatch`] for the agent itself, which goes on when the message is done.
    pub(crate) fn perform(&mut self, message: Message) -> Result<(), OsError> {
        let result = self.handle(message, Origin::Action);
        let settled = self.settle();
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
        while let Some(job) = self.jobs.finished() {
            self.finish_job(job);
            self.settle_and_show_errors();
        }
        // All timers share one limit for what follows from them.
        let due = self.store.take_due_timers((self.clock)(), MAX_TIMERS).unwrap_or_default();
        if !due.is_empty() {
            due.into_iter().for_each(|timer| self.enqueue(timer.message, Origin::Timer));
            self.settle_and_show_errors();
        }
        self.run_due_tasks();
        self.take_reading();
        self.end_old_hints();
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
    fn runs_agent_code(&self, window_id: &str) -> bool {
        match self.windows.get(window_id) {
            Some(window) => window.runs_agent_code(),
            None => self.app(window_id).is_some_and(was_patched),
        }
    }

    /// The latest events, oldest first.
    pub fn events(&self) -> impl Iterator<Item = &EventRecord> {
        self.events.iter()
    }

    /// The memory of the OS, where the harness also keeps its journal.
    pub fn store(&mut self) -> &mut dyn EventStore {
        self.store.as_mut()
    }

    /// Makes one message happen. What follows from it waits in the queue.
    fn handle(&mut self, mut message: Message, origin: Origin) -> Result<(), OsError> {
        match message.msg_type.as_str() {
            "os.type" => return self.type_in_program(&message),
            settings::SECRET => return self.keep_secret(message),
            _ => {}
        }
        let picture = take_pixels(&mut message);
        let is_logged = message.actor != Actor::System || !UNLOGGED.contains(&&*message.msg_type);
        let event = if is_logged { self.log(message)? } else { self.unlogged(message) };
        let message = &event.message;
        if message.msg_type.starts_with("os.") {
            return self.handle_os_message(message);
        }
        let is_action = matches!(origin, Origin::Action);
        if is_action {
            self.check_moment(&message.actor)?;
        }
        let code_was_patched = self.runs_agent_code(&message.window_id);
        let title = self.app(&message.window_id).map_or("", |app| app.title());
        let step = match origin {
            Origin::Action => Some(Step::new(&event, title, false)),
            Origin::Timer => Some(self.history.timer_step(&event, title)),
            Origin::PartOf(step) => step,
        };
        let app = self.app_mut(&message.window_id)?;
        let capabilities = app.capabilities();
        let before = app.snapshot();
        let mut received = message.clone();
        if let Some(pixels) = picture {
            received.payload["picture"]["pixels"] = pixels;
        }
        let commands = app.update(received);
        let after = app.snapshot();
        let changed = before != after;

        if let Some(step) = &step
            && changed
            && message.window_id != BAR_ID
        {
            self.history.record_app(self.store.as_mut(), &event, step, before, after)?;
        }
        if changed {
            self.windows.grow(&message.window_id);
        }
        if is_action {
            if changed {
                self.set_hint(&message.window_id, None);
            }
            self.notice(&event);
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
        Ok(())
    }

    /// Whether something that followed from this event still runs or waits for a person.
    pub(crate) fn is_open(&self, seq: u64) -> bool {
        self.running.contains(&seq) || self.questions.iter().any(|it| it.request.belongs_to(seq))
    }

    /// Puts a message on the event bus.
    pub(crate) fn log(&mut self, message: Message) -> Result<EventRecord, OsError> {
        let event = self.store.append((self.clock)(), &message)?;
        self.events.push_back(event.clone());
        if self.events.len() > RECENT_EVENTS {
            self.events.pop_front();
        }
        if event.seq % FORGET_EVERY == 0 {
            self.store.keep_events(KEPT_EVENTS)?;
        }
        self.version += 1;
        Ok(event)
    }

    /// A message that is not worth remembering.
    fn unlogged(&mut self, message: Message) -> EventRecord {
        self.version += 1;
        EventRecord { seq: self.last_seq(), at_ms: (self.clock)(), message }
    }

    pub(crate) fn last_seq(&self) -> u64 {
        self.events.back().map_or(0, |event| event.seq)
    }

    /// A number for a question or a ticket that was not used before.
    pub(crate) fn next_id(&mut self) -> u64 {
        self.last_id += 1;
        self.last_id
    }
}

/// Takes the pixels out of a picture. The app gets them, but the event bus only remembers that
/// there was a picture: it would soon hold nothing else.
fn take_pixels(message: &mut Message) -> Option<Value> {
    message.payload.pointer_mut("/picture/pixels").map(Value::take)
}
