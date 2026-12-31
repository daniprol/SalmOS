//! The SalmOS brain. It depends only on `os-core` and Lua, and never touches the screen, the
//! network or the database directly.
//!
//! - [`runtime`]: the Elm loop. Start reading here.
//! - [`desktop`]: windows, and the `os.` messages that control them.
//! - `compare`: what is different between two texts.
//! - [`history`]: undo, redo and time travel.
//! - [`permissions`]: who may do what.
//! - `origin`: which content is not from the person, and where it went.
//! - `taking`: files that the person drops or pastes.
//! - `marking`: marks what an agent did in a window or a file.
//! - `question`: what a person is asked before something destructive.
//! - [`effects`]: carries out the commands that apps return.
//! - [`jobs`]: slow work on background threads.
//! - `kept_view`: the last view of an app, so that nobody makes it twice.
//! - `wall`: keeps the desktop alive when an app crashes.
//! - [`registry`]: which apps exist and how to start them.
//! - [`lua`]: apps and live patches written in Lua.
//! - [`wasm`]: apps that are WebAssembly programs.
//! - [`harness`]: the AI agent and its tools.
//! - `other_agents`: agents of others, such as Codex, that do a request instead.
//! - [`services`]: outside services with an account of the person, such as GitHub.
//! - [`drawer`]: the saved apps.
//! - `reviews`: what the agent finds in the code of somebody else's app.
//! - [`skills`]: how the agent does certain kinds of work, as text.
//! - `builds`: the apps that an agent makes in the background, with their tests.
//! - [`search`]: what the Ctrl+K box finds.
//! - [`apps`]: the built-in Rust apps.

pub mod apps;
mod branches;
mod builds;
mod callers;
mod compare;
pub mod desktop;
pub mod documents;
mod drawer;
pub mod effects;
mod handing;
pub mod harness;
pub mod history;
pub mod jobs;
mod kept_view;
pub mod lua;
mod marking;
mod origin;
mod other_agents;
mod people;
pub mod permissions;
mod question;
pub mod registry;
mod reviews;
pub mod runtime;
pub mod search;
pub mod services;
pub mod skills;
mod spelling;
mod taking;
mod visits;
mod wall;
pub mod wasm;

pub use question::visible;

/// Runs an app and its tests without a desktop, for whoever writes one.
pub mod checks {
    pub use crate::builds::checks::{Report, check_app, check_program};
    pub use crate::builds::code::{Files, MAIN, SAMPLES, TESTS};
    pub use crate::wasm::packages::program_in;
}
