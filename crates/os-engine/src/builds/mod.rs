//! Builds: apps that an agent makes in the background, with several files and tests, and that wait
//! until the person looks at them, tries them and installs them.
//!
//! - [`code`]: the files of a build, and how they become the one Lua file of an app.
//! - [`checks`]: starts the app without a desktop, uses it, and runs its tests.
//! - [`room`]: what an app can do while it is tested or tried: only touch files that are its own.
//! - [`projects`]: the builds, and the folder where they are kept. `paths` says which files fit there.
//! - `making`: what the agent calls to start a build and to change it.
//! - [`trial`]: a window for an app that is not installed, which can only reach its room.
//! - [`staging`]: what the person does with a build: read it, install it, remove it.
//!
//! Nothing here installs an app by itself. An installed app is an app of the [`crate::drawer`], so it
//! stays an agent's code.

pub mod checks;
pub mod code;
mod making;
mod paths;
pub mod projects;
pub mod room;
pub mod staging;
#[cfg(test)]
mod tests;
pub mod trial;

pub use checks::Report;
pub use code::Files;
pub use projects::{Project, Projects};
pub use room::Trial;
