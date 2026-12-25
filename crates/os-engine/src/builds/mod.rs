//! Builds: apps that an agent makes in the background, with several files and tests, and that wait
//! until the person looks at them, tries them and installs them.
//!
//! - [`code`]: the files of a build, and how they become the one Lua file of an app.
//! - [`checks`]: starts the app without a desktop, uses it, and runs its tests.
//! - [`room`]: what an app can do while it is tested or tried: only touch files that are its own.
//! - [`projects`]: the builds, and the folder where they are kept.
//! - [`staging`]: the `os.` messages of the person: try, install, ask for a change, remove.
//!
//! Nothing here installs an app by itself. An installed app is an app of the [`crate::drawer`], so it
//! stays an agent's code.

pub mod checks;
pub mod code;
pub mod projects;
pub mod room;
pub mod staging;

pub use checks::Report;
pub use code::Files;
pub use projects::Projects;
pub use room::Trial;
