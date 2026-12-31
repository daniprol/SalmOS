//! The `salmos` program. It only connects the parts: the engine does the thinking, the adapters
//! touch the outside world.
//!
//! - [`options`]: the flags.
//! - [`folders`]: where the files are when no flag says it.
//! - [`start`]: brings the OS up from the flags: themes, apps, memory, first start.
//! - [`brains`]: the language model that was chosen.
//! - [`sharing`]: who can come to this desktop: `--server`, invitations, and the person's devices.
//! - [`devices`]: the other computers of the person, and whose desktop is on this screen.
//! - `local`: this computer's desktop in a window.
//! - `viewer`: somebody else's desktop in a window, `--connect`.
//! - `people`: who else is here, in the taskbar of both.
//! - [`headless`]: the desktop as text, driven by commands.
//! - [`packages`]: `salmos app`, for people who write apps.
//! - [`mcp`]: `salmos mcp`, for the connections of the agent.
//! - [`skills`]: `salmos skill`, for the skills of the agent.
//! - [`installer`]: `salmos update` and `salmos uninstall`.

mod brains;
mod devices;
mod env_file;
mod folders;
mod headless;
mod installer;
#[cfg(test)]
mod language_tests;
#[cfg(feature = "gui")]
mod local;
mod mcp;
mod options;
mod packages;
#[cfg(feature = "gui")]
mod people;
mod sharing;
mod skills;
mod start;
#[cfg(feature = "gui")]
mod viewer;

use std::process::ExitCode;

#[cfg(windows)]
use os_adapters::browser;
use os_adapters::{office, paper, picture, table};
use os_core::OsError;
#[cfg(feature = "gui")]
use os_core::{Language, language};

use options::{Job, Options};

fn main() -> ExitCode {
    if let Some(page) = picture_page() {
        // Whoever started it reads what went wrong from the missing answer.
        return picture::read_from_stdin(page).map_or(ExitCode::FAILURE, |()| ExitCode::SUCCESS);
    }
    if std::env::args().nth(1).as_deref() == Some(paper::READER) {
        let done = paper::read_from_stdin(&std::env::args().nth(2).unwrap_or_default());
        return done.map_or(ExitCode::FAILURE, |()| ExitCode::SUCCESS);
    }
    if std::env::args().nth(1).as_deref() == Some(table::CALCULATOR) {
        let done = table::calculate_from_stdin(&std::env::args().nth(2).unwrap_or_default());
        return done.map_or(ExitCode::FAILURE, |()| ExitCode::SUCCESS);
    }
    if let Some(done) = office::work_from_stdin(std::env::args().skip(1)) {
        return done.map_or(ExitCode::FAILURE, |()| ExitCode::SUCCESS);
    }
    #[cfg(windows)]
    if std::env::args().nth(1).as_deref() == Some(browser::BRIDGE) {
        let done = browser::run_bridge(std::env::args().skip(2));
        // The Browser app shows these words.
        let done = done.inspect_err(|error| eprintln!("{error}"));
        return done.map_or(ExitCode::FAILURE, |()| ExitCode::SUCCESS);
    }
    let options = Options::from_command_line();
    let result = match &options.job {
        Some(Job::ForgetKeys) => installer::forget_keys(&options),
        Some(Job::App(job)) => packages::run(job),
        Some(Job::Mcp { keys, job }) => mcp::run(job, keys.clone(), &options),
        Some(Job::Skill(skill)) => skills::run(skill),
        Some(job) => installer::run(job),
        None if options.headless => headless::run(&options),
        None => open_window(&options),
    };
    result.unwrap_or_else(|error| {
        eprintln!("salmos: {error}");
        ExitCode::FAILURE
    })
}

/// SalmOS starts itself a second time to open a photo or a PDF: see [`picture`].
fn picture_page() -> Option<usize> {
    let mut arguments = std::env::args().skip(1);
    (arguments.next()? == picture::READER).then(|| arguments.next()?.parse().ok()).flatten()
}

#[cfg(feature = "gui")]
fn open_window(options: &Options) -> Result<ExitCode, OsError> {
    let locale = sys_locale::get_locale().unwrap_or_default();
    language::speak(Language::of_locale(&locale));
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
