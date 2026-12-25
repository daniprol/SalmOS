//! The SalmOS contracts. Everything else in the workspace depends on this crate, and this
//! crate depends on nothing but serde. Read it top to bottom to understand the whole OS:
//!
//! 1. [`ui`]: what a window can contain (the widget tree).
//! 2. [`event`]: what can happen (messages) and what an app can ask for (commands).
//! 3. [`app`]: what an app is.
//! 4. [`agent`]: what an AI agent sees and the seven tools it has.
//! 5. [`history`]: what is remembered, so that anything can be undone.
//! 6. [`page`]: a web page as data.
//! 7. [`ports`]: the traits that connect the engine to the outside world.
//! 8. [`theme`]: how a desktop looks.

pub mod agent;
pub mod app;
pub mod error;
pub mod event;
pub mod history;
pub mod memory_store;
pub mod page;
pub mod ports;
pub mod theme;
pub mod ui;

pub use agent::{AgentRequest, BouncerDecision, ToolCall, ToolResult};
pub use app::{App, AppInfo, AppState, Capability, ChangeInfo, SystemInfo, WindowInfo};
pub use error::OsError;
pub use event::{Actor, Command, EventRecord, Message};
pub use history::{Change, ChangeKind, JournalStep, Rect, SavedWindow, Timer};
pub use memory_store::InMemoryEventStore;
pub use page::{Browsed, Browser, Page, PageAction, PagePart};
pub use ports::{Brain, EventStore, NetPacket, PatchOp, Renderer, Role, Transport};
pub use theme::Theme;
pub use ui::{
    AgentStatus, ButtonKind, Desktop, IconName, Interaction, TextAlign, TextStyle, UiNode,
};
