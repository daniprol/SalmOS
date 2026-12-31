//! The traits between the engine and the outside world. Together with [`crate::App`] these
//! are the only five traits in the OS.
//!
//! Smaller ports are plain functions, `Arc<dyn Fn ..>`, that `os-bin` gives the engine. Each one is next to
//! what it is about:
//!
//! - web pages: `page::Browser`, `page::Fetcher`; pictures: `picture::PictureReader`
//! - documents: `document::files` (`FileReader`, `FileWriter`, `PictureFinder`, `PictureAdder`, `Printer`),
//!   `document::results::Calculator`
//! - themes: `ThemeReader`, `ThemeRemover` below; apps: `package::PackageReader`, `build::FitCheck`,
//!   `program::Computer`
//! - people and services: `mail::TellNews` and the functions in `mail::Mail`, `chat::ChatConnect`,
//!   `remote::JoinDesktop`, `online::Call`, `service::CallService`, `service::SignInTo`
//! - the rest: `settings::KeepSecret`, `spelling::WrongWords`, `spelling::Suggest`

use std::sync::Arc;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::agent::{AgentRequest, Progress, ToolCall};
use crate::error::OsError;
use crate::event::{EventRecord, Message};
use crate::history::{Change, JournalStep, Timer};
use crate::language::tr;
use crate::package::Package;
use crate::paper::PictureForModel;
use crate::picture::Picture;
use crate::quick::{Quick, QuickAnswer};
use crate::remote::{PictureName, Welcome};
use crate::run::Run;
use crate::share::Baggage;
use crate::ui::Desktop;
use crate::usage::{LlmCall, Usage};

/// Shows the desktop: on a screen, or as text for tests and agents.
pub trait Renderer {
    fn render(&mut self, desktop: &Desktop) -> Result<(), OsError>;
}

/// The memory of the OS.
pub trait EventStore {
    /// Adds a message to the event bus and gives it the next `seq`.
    fn append(&mut self, at_ms: u64, message: &Message) -> Result<EventRecord, OsError>;
    /// Every event with a `seq` greater than `seq`, oldest first.
    fn events_since(&self, seq: u64) -> Result<Vec<EventRecord>, OsError>;
    /// Keeps the latest `count` events and forgets the older ones.
    fn keep_events(&mut self, count: usize) -> Result<(), OsError>;

    /// Adds a change at the end of the undo history.
    fn push_change(&mut self, change: &Change) -> Result<(), OsError>;
    /// Keeps the first `len` changes and forgets the rest.
    fn truncate_changes(&mut self, len: usize) -> Result<(), OsError>;
    /// Forgets the oldest `count` changes.
    fn drop_oldest_changes(&mut self, count: usize) -> Result<(), OsError>;
    /// All changes, oldest first.
    fn changes(&self) -> Result<Vec<Change>, OsError>;

    /// Stores an agent step. The same `(task_id, step)` replaces the earlier one.
    fn put_step(&mut self, step: &JournalStep) -> Result<(), OsError>;
    /// The steps of one task, in order.
    fn steps(&self, task_id: &str) -> Result<Vec<JournalStep>, OsError>;
    /// The steps of all tasks that never got a result.
    fn unfinished_steps(&self) -> Result<Vec<JournalStep>, OsError>;

    /// Stores a run of an agent. The same id replaces the earlier one.
    fn put_run(&mut self, run: &Run) -> Result<(), OsError>;
    /// All runs, in the order in which they were first stored.
    fn runs(&self) -> Result<Vec<Run>, OsError>;
    /// Forgets a run and its steps.
    fn remove_run(&mut self, id: &str) -> Result<(), OsError>;

    fn add_timer(&mut self, due_ms: u64, message: &Message) -> Result<Timer, OsError>;
    /// Removes and returns the timers that are due, earliest first, but not more than `max`.
    fn take_due_timers(&mut self, now_ms: u64, max: usize) -> Result<Vec<Timer>, OsError>;
    /// When the next timer is due.
    fn next_timer_ms(&self) -> Result<Option<u64>, OsError>;
    /// The timers that a window is waiting for.
    fn timers_of(&self, window_id: &str) -> Result<Vec<Timer>, OsError>;
    fn remove_timers_of(&mut self, window_id: &str) -> Result<(), OsError>;

    fn add_llm_call(&mut self, call: &LlmCall) -> Result<(), OsError>;
    /// The calls to language models at or after this moment, oldest first.
    fn llm_calls_since(&self, at_ms: u64) -> Result<Vec<LlmCall>, OsError>;

    /// Small named values, such as the open windows and the chosen theme.
    fn set_value(&mut self, key: &str, value: &Value) -> Result<(), OsError>;
    fn value(&self, key: &str) -> Result<Option<Value>, OsError>;
}

/// The AI. Calls may take seconds, so the engine makes them on a background thread.
pub trait Brain: Send {
    /// A question without tools, see [`crate::quick`]. The instructions for it in the engine describe `state`.
    /// `pictures` belong to it, such as the pages of a scan.
    fn quick(
        &mut self,
        about: Quick,
        state: &Value,
        pictures: &[PictureForModel],
    ) -> Result<QuickAnswer, OsError>;
    /// `tell` may be called with news while the answer is on its way. The answer itself is only the
    /// result.
    fn reason(
        &mut self,
        request: &AgentRequest,
        tell: &mut dyn FnMut(Progress),
    ) -> Result<Vec<ToolCall>, OsError>;
    /// The same AI once more, so that a second agent need not wait for the first. `None` when there
    /// can be only one.
    fn another(&self) -> Option<Box<dyn Brain>> {
        None
    }
    /// What the calls since the last time cost, also the ones that failed. Brains that cost
    /// nothing have nothing to say.
    fn take_usage(&mut self) -> Vec<Usage> {
        Vec::new()
    }
    /// Whether the model can be reached, without a real question: a wrong key or address is an error.
    /// Must cost nothing.
    fn check(&mut self) -> Result<(), OsError> {
        Ok(())
    }
    /// Who answers, such as the name of a model. It stands in the middle of a sentence.
    fn name(&self) -> String {
        tr("an agent").into()
    }
}

/// Takes the text of a theme, and returns its id and name.
pub type ThemeReader = Arc<dyn Fn(&str) -> Result<(String, String), OsError>>;
/// Takes the id of a theme.
pub type ThemeRemover = Arc<dyn Fn(&str) -> Result<(), OsError>>;

/// The themes that the person adds from a file or a link. An adapter keeps them, because the engine knows
/// only their names. What is in a theme is somebody else's: both functions refuse one that could hide a
/// question of the OS, and choose an id and a name that say nothing else.
#[derive(Clone)]
pub struct ThemeShelf {
    /// The ids of those that were added before.
    pub added: Vec<String>,
    /// Reads a theme for a preview, and returns its id and name. It is not kept.
    pub read: ThemeReader,
    /// Keeps a theme for good, and returns its id and name. Never replaces another one.
    pub keep: ThemeReader,
    /// Forgets the one with this id.
    pub remove: ThemeRemover,
}

/// One end of a connection between two SalmOS computers.
pub trait Transport: Send {
    fn send(&mut self, packet: &NetPacket) -> Result<(), OsError>;
    /// The next packet, or `None` when there is none yet. Fails when the connection closed.
    fn try_recv(&mut self) -> Result<Option<NetPacket>, OsError>;
}

/// The packets. The host owns the state. Viewers send messages and receive differences.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "packet", rename_all = "SCREAMING_SNAKE_CASE")]
pub enum NetPacket {
    /// Viewer to host: who I am, and the secret that decides my role.
    Hello {
        name: String,
        token: String,
        /// The [`crate::remote::WIRE`] of the viewer.
        #[serde(default)]
        wire: u32,
    },
    /// Host to viewer, after a good HELLO: whose desktop it is, and what the viewer may do.
    Welcome(Welcome),
    /// Viewer to host: send me the desktop from now on. Nobody looks at it now if I don't want the large pictures.
    Subscribe {
        #[serde(default = "yes")]
        pictures: bool,
    },
    /// Viewer to host: do this. The host replaces the actor and checks the role.
    Dispatch { message: Message },
    /// Host to viewer: the whole [`Desktop`]. It is JSON, because the host can be newer and have something in it that
    /// this SalmOS doesn't know.
    Snapshot { version: u64, desktop: Value },
    /// Host to viewer: what changed since `version - 1`.
    Patch { version: u64, ops: Vec<PatchOp> },
    /// Host to viewer: a large picture, for the next change. It has a form of its own on the way, never JSON.
    #[serde(skip)]
    Picture { name: PictureName, picture: Arc<Picture> },
    /// Viewer to host: everything up to this version is here. Only with [`crate::remote::WIRE`] 1.
    Got { version: u64 },
    /// Both ways: where somebody is looking.
    Presence { name: String, window_id: Option<String> },
    /// Viewer to host: I am another computer of the same person and take this along.
    Fetch { what: Baggage },
    /// Host to viewer: here it is.
    Package { package: Box<Package> },
}

/// Changes one value of the desktop's JSON, by JSON pointer. A viewer with [`crate::remote::WIRE`] 0 knows only the first two.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum PatchOp {
    Set {
        path: String,
        value: Value,
    },
    Remove {
        path: String,
    },
    /// In a text, `add` comes in the place of `remove` bytes from `at` on.
    Edit {
        path: String,
        at: usize,
        remove: usize,
        add: String,
    },
    /// The same with the items of a list.
    Splice {
        path: String,
        at: usize,
        remove: usize,
        add: Vec<Value>,
    },
}

fn yes() -> bool {
    true
}
