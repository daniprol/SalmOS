//! The Elm loop. Everything that happens goes through [`Runtime::dispatch`]:
//!
//! 1. The message goes on the event bus, so it is never lost.
//! 2. `os.` messages go to [`crate::desktop`], all others to the app's `update`.
//! 3. If the app changed, the change goes into [`crate::history`].
//! 4. The commands that `update` returned go through the gate in [`crate::permissions`] and
//!    then to [`crate::effects`]. Their results are new messages, so this starts again at 1.
//!
//! Timers and finished background jobs come in through [`Runtime::tick`].

mod agent_api;
#[cfg(test)]
pub(crate) mod test_app;
#[cfg(test)]
mod tests;

use std::collections::VecDeque;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use os_core::{App, EventRecord, EventStore, Message, OsError, ToolResult};

use crate::desktop::{BAR_ID, Windows};
use crate::effects::{Request, Workspace};
use crate::history::{History, Step};
use crate::jobs::Jobs;
use crate::permissions::Question;
use crate::registry::Registry;

pub use agent_api::AgentPrompt;

/// The most messages that one message can lead to. Two apps that keep answering each other
/// stop here.
const MAX_CHAIN: usize = 100;
/// How many events system apps such as the inspector can see.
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
    /// `(id, name)` of every theme.
    pub themes: Vec<(String, String)>,
    /// Milliseconds since 1970.
    pub clock: Box<dyn Fn() -> u64>,
}

/// Where a message comes from. The history needs this to know what belongs together.
pub(crate) enum Origin {
    /// Somebody did something new.
    Action,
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

    pub(crate) theme: String,
    pub(crate) windows: Windows,
    /// The app that draws the menu bar. It gets messages, but has no window.
    pub(crate) bar: Option<Box<dyn App>>,
    pub(crate) history: History,
    /// The latest events, oldest first.
    pub(crate) events: VecDeque<EventRecord>,

    /// Messages that wait for their turn.
    pub(crate) queue: VecDeque<(Message, Origin)>,
    pub(crate) jobs: Jobs,
    /// Commands that wait for a person. Only the first one is on the screen.
    pub(crate) questions: VecDeque<Question>,
    /// What the harness has to collect.
    pub(crate) prompts: VecDeque<AgentPrompt>,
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
            theme: String::new(),
            windows: Windows::default(),
            history,
            events: VecDeque::new(),
            queue: VecDeque::new(),
            jobs: Jobs::default(),
            questions: VecDeque::new(),
            prompts: VecDeque::new(),
            results: VecDeque::new(),
            version: 1,
            observed_version: 0,
            last_id: 0,
        };
        runtime.restore_session()?;
        runtime.announce_changed_files();
        runtime.settle()?;
        Ok(runtime)
    }

    /// The single entrance: makes one message happen, with everything that follows from it.
    ///
    /// The result is about this message. Problems further down the chain appear as an error on
    /// the window they belong to.
    pub fn dispatch(&mut self, message: Message) -> Result<(), OsError> {
        let result = self.handle(message, Origin::Action);
        let settled = self.settle();
        result.and(settled)
    }

    /// Delivers the timers that are due and the results of finished background jobs. Never
    /// waits. Returns whether anything happened.
    pub fn tick(&mut self) -> bool {
        let version = self.version;
        while let Some(job) = self.jobs.finished() {
            self.finish_job(job);
            self.settle_and_show_errors();
        }
        let now = (self.clock)();
        for timer in self.store.take_due_timers(now).unwrap_or_default() {
            let window_id = timer.message.window_id.clone();
            if let Err(error) = self.handle(timer.message, Origin::Timer) {
                self.set_error(&window_id, Some(error.to_string()));
            }
            self.settle_and_show_errors();
        }
        self.version != version
    }

    /// Works until no background job is left. Returns false when that takes longer than
    /// `timeout`. For tests and the headless mode.
    pub fn run_until_idle(&mut self, timeout: Duration) -> bool {
        let deadline = Instant::now() + timeout;
        self.tick();
        while self.jobs.pending() > 0 {
            let time_left = deadline.saturating_duration_since(Instant::now());
            let Some(job) = self.jobs.wait(time_left) else {
                return false;
            };
            self.finish_job(job);
            self.settle_and_show_errors();
            self.tick();
        }
        true
    }

    /// Grows with everything that could change the screen. The same number means that there is
    /// nothing to draw.
    pub fn version(&self) -> u64 {
        self.version
    }

    /// The app in a window, for example to read its model.
    pub fn app(&self, window_id: &str) -> Option<&dyn App> {
        if window_id == BAR_ID {
            return self.bar.as_deref();
        }
        self.windows.get(window_id).map(|window| window.app.as_ref())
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
    fn handle(&mut self, message: Message, origin: Origin) -> Result<(), OsError> {
        let event = self.log(message)?;
        let message = &event.message;
        if message.msg_type.starts_with("os.") {
            return self.handle_os_message(message);
        }
        let step = match origin {
            Origin::Action => Some(Step::new(&event, false)),
            Origin::Timer => Some(Step::new(&event, true)),
            Origin::PartOf(step) => step,
        };

        let is_bar = message.window_id == BAR_ID;
        let code_was_patched =
            self.windows.get(&message.window_id).is_some_and(|window| window.runs_agent_code());
        let app = match &mut self.bar {
            Some(bar) if is_bar => bar,
            _ => match self.windows.get_mut(&message.window_id) {
                Some(window) => &mut window.app,
                None => return Err(OsError::UnknownWindow(message.window_id.clone())),
            },
        };
        let capabilities = app.capabilities();
        let before = app.snapshot();
        let commands = app.update(message.clone());
        let after = app.snapshot();

        if let Some(step) = &step
            && before != after
            && !is_bar
        {
            self.history.record_app(self.store.as_mut(), &event, step, before, after)?;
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

    /// Handles the queue until it is empty and then saves the session, so that a crash loses
    /// nothing.
    pub(crate) fn settle(&mut self) -> Result<(), OsError> {
        let mut result = Ok(());
        let mut handled = 0;
        while let Some((message, origin)) = self.queue.pop_front() {
            let window_id = message.window_id.clone();
            handled += 1;
            if handled > MAX_CHAIN {
                self.queue.clear();
                let error = format!("stopped after {MAX_CHAIN} messages that caused each other");
                self.set_error(&window_id, Some(error.clone()));
                result = Err(OsError::Invalid(error));
            } else if let Err(error) = self.handle(message, origin) {
                self.set_error(&window_id, Some(error.to_string()));
            }
        }
        result.and(self.save_session())
    }

    /// For work that nobody waits for: a problem is shown on the front window instead.
    fn settle_and_show_errors(&mut self) {
        if let Err(error) = self.settle()
            && let Some(front) = self.windows.front().map(|window| window.id.clone())
        {
            self.set_error(&front, Some(error.to_string()));
        }
    }

    /// Puts a message on the event bus.
    pub(crate) fn log(&mut self, message: Message) -> Result<EventRecord, OsError> {
        let event = self.store.append((self.clock)(), &message)?;
        self.events.push_back(event.clone());
        if self.events.len() > RECENT_EVENTS {
            self.events.pop_front();
        }
        self.version += 1;
        Ok(event)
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
