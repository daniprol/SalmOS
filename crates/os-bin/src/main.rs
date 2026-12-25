//! The `salmos` program. It only connects the parts: the engine does the thinking, the adapters
//! touch the outside world.
//!
//! - [`options`]: the flags.
//! - [`start`]: brings the OS up from the flags: themes, apps, memory, first start.
//! - [`brains`]: the language model that was chosen.
//! - [`sharing`]: `--server`, for the window and for the headless mode.
//! - `local`: this computer's desktop in a window.
//! - `viewer`: somebody else's desktop in a window, `--connect`.
//! - `people`: who else is here, in the menu bar of both.
//! - [`headless`]: the desktop as text, driven by commands.

mod brains;
mod headless;
#[cfg(feature = "gui")]
mod local;
mod options;
#[cfg(feature = "gui")]
mod people;
mod sharing;
mod start;
#[cfg(feature = "gui")]
mod viewer;

use std::process::ExitCode;

use os_core::OsError;

use options::Options;

fn main() -> ExitCode {
    let options = Options::from_command_line();
    let result = if options.headless { headless::run(&options) } else { open_window(&options) };
    result.unwrap_or_else(|error| {
        eprintln!("salmos: {error}");
        ExitCode::FAILURE
    })
}

#[cfg(feature = "gui")]
fn open_window(options: &Options) -> Result<ExitCode, OsError> {
    match &options.connect {
        Some(link) => viewer::run(options, link)?,
        None => local::run(options)?,
    }
    Ok(ExitCode::SUCCESS)
}

#[cfg(not(feature = "gui"))]
fn open_window(_: &Options) -> Result<ExitCode, OsError> {
    Err(OsError::Screen("this program was built without a window, so it needs --headless".into()))
}
