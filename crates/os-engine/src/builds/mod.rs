//! Builds: apps that an agent makes in the background, with several files and tests, and that wait
//! until the person looks at them, tries them and installs them.
//!
//! - [`code`]: the files of a build, and how they become the one Lua file of an app.
//! - [`checks`]: starts the app without a desktop, uses it, and runs its tests.
//! - [`room`]: what an app can do while it is tested or tried: only touch files that are its own.
//! - [`projects`]: the builds. `on_disk` is the folder where they are kept, and `paths` says which files
//!   fit there.
//! - `agent`: the tools of the agent that makes the app, and `look`: what it sees.
//! - `making`: starts a build, changes its files and checks them.
//! - `request`: what starts an agent on a build.
//! - `task`: makes a build from something that the agent did, and `task_files` finds its files.
//! - [`trial`]: a window for an app that is not installed, which can only reach its room.
//! - [`staging`]: what the person does with a build: read it, install it, remove it.
//!
//! Nothing here installs an app by itself. An installed app is an app of the [`crate::drawer`], so it
//! stays an agent's code.

pub(crate) mod agent;
pub mod checks;
pub mod code;
pub(crate) mod look;
mod making;
mod on_disk;
mod paths;
mod projects;
mod request;
pub mod room;
pub mod staging;
mod task;
mod task_files;
#[cfg(test)]
mod tests;
pub mod trial;

pub(crate) use agent::Answer;
pub use checks::Report;
pub(crate) use paths::replace_once;
pub use projects::{Project, Projects};
pub(crate) use request::build_of;
pub use room::Trial;
