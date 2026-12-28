//! Starts the app of a build without a desktop, uses every widget once, and runs its tests.
//!
//! - [`stage`] and [`running`]: an app without a desktop. [`commands`] does what it asks for.
//! - [`tested`]: such an app, in Lua or as a WebAssembly program.
//! - [`widgets`]: what a person can do and read in a view.
//! - [`walk`]: uses every widget once.
//! - [`lua_tests`]: runs `tests.lua`, with the words in [`vocabulary`] and [`handle`].
//! - [`imitations`]: buttons that stand for tabs, and numbers that nobody can read.
//! - [`rehearsal`]: the same for a small change, without tests.
//! - [`useless`]: functions of a patch that change nothing.
//! - [`controls`]: widgets that forget what the person did.
//! - [`problems`]: what went wrong, in few words.

mod commands;
mod controls;
mod handle;
mod imitations;
mod lua_tests;
mod problems;
pub mod rehearsal;
mod running;
mod shown;
mod stage;
mod tested;
#[cfg(test)]
mod tests;
mod useless;
mod vocabulary;
mod walk;
mod widgets;

use std::fs;
use std::path::Path;
use std::rc::Rc;
use std::time::{Duration, Instant};

use os_core::{Capability, FitCheck, IconName, May, UiNode};

use super::code::{Files, mistakes, one_file};
use problems::{Fits, Problems};
use stage::Stage;
use tested::Code;

/// The time for everything, and the part of it for the widgets. What has begun is finished, which
/// can take a few seconds more.
const MAX_TIME: Duration = Duration::from_secs(20);
const WALK_TIME: Duration = Duration::from_secs(8);
/// How many problems of each kind the report lists.
const MAX_CRASHES: usize = 8;
const MAX_MISFITS: usize = 5;
const MAX_FAILED: usize = 8;

/// What came out.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Report {
    /// How many tests passed.
    pub passed: usize,
    /// What went wrong, in words that help an agent to repair it. Empty when the app is fine.
    pub problems: Vec<String>,
    /// What the tests wrote with `print`, for the agent that looks for a mistake.
    pub printed: Vec<String>,
    /// The files that a test compared with what the task wrote, and that were the same.
    pub same_as_task: Vec<String>,
    /// What the app says about itself. `None` when it doesn't start.
    pub about: Option<About>,
}

impl Report {
    /// The app could not even be started.
    pub fn crashed(problem: String) -> Self {
        Report { problems: vec![problem], ..Report::default() }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct About {
    pub title: String,
    pub icon: IconName,
    pub may: May,
    /// The first thing that the person sees.
    pub view: UiNode,
}

/// Runs everything. It takes up to a few seconds, so it belongs on a background thread. `folder` is
/// for this run alone, and is deleted at the end. `fits` finds what is cut off in a view.
pub fn check_app(id: &str, files: &Files, folder: &Path, fits: Option<&FitCheck>) -> Report {
    let problems = mistakes(files);
    if !problems.is_empty() {
        return Report { problems, ..Report::default() };
    }
    check_code(id, Code::Lua(one_file(files)), files, folder, fits)
}

/// The same for a WebAssembly program. `files` has its tests in Lua, and the samples.
pub fn check_program(
    id: &str,
    program: &[u8],
    files: &Files,
    folder: &Path,
    fits: Option<&FitCheck>,
) -> Report {
    check_code(id, Code::Program(program.to_vec()), files, folder, fits)
}

fn check_code(
    id: &str,
    code: Code,
    files: &Files,
    folder: &Path,
    fits: Option<&FitCheck>,
) -> Report {
    let stage = Stage { id, files: Rc::new(files.clone()), code, folder };
    let report = run(&stage, fits);
    // The next check starts with an empty folder in any case.
    let _ = fs::remove_dir_all(folder);
    report
}

fn run(stage: &Stage, fits: Option<&FitCheck>) -> Report {
    let started = Instant::now();
    let mut crashes = Problems::new(MAX_CRASHES);
    let mut fits = Fits::new(fits, MAX_MISFITS);
    let mut app = match stage.load() {
        Ok(app) => app,
        Err(error) => {
            crashes.add(walk::OPENS, &error);
            let problems = crashes.finish("");
            return Report { problems, ..Report::default() };
        }
    };
    let forbidden: Vec<_> = app.capabilities.iter().filter_map(forbidden_capability).collect();
    let opens = walk::open(stage, &mut app, true, &mut crashes, &mut fits);
    let about = Some(About {
        title: app.app.app().title().into(),
        icon: app.app.app().icon(),
        may: May::of(app.app.app()),
        view: app.view.clone(),
    });
    let mut report = Report { about, ..Report::default() };
    if !opens || !forbidden.is_empty() {
        // Everything else would only fail because of this.
        report.problems = [forbidden, crashes.finish("errors")].concat();
        return report;
    }

    let walk_ends = started + WALK_TIME;
    walk::first_view(stage, &mut app, true, walk_ends, &mut crashes, &mut fits);
    walk::long_walk(stage, &mut app, walk_ends, &mut crashes, &mut fits);
    if stage.has_samples() {
        // Like this the person has it on the first day.
        walk::first_view(stage, &mut app, false, walk_ends, &mut crashes, &mut fits);
    }
    let mut failed = Problems::new(MAX_FAILED);
    let said = lua_tests::run_tests(stage, app, started + MAX_TIME, &mut failed, &mut fits);
    (report.passed, report.printed, report.same_as_task) =
        (said.passed, said.printed, said.same_as_task);
    let crashes = crashes.finish("errors when every widget was used once");
    let misfits = fits.problems.finish("places where something looks wrong");
    report.problems = [crashes, failed.finish("failing tests"), misfits].concat();
    report
}

/// An app that an agent makes only works with its own window.
fn forbidden_capability(capability: &Capability) -> Option<String> {
    let (name, what) = match capability {
        Capability::Desktop => ("desktop", "control the desktop or other windows"),
        Capability::Web => ("web", "use the web"),
        Capability::Mail => ("mail", "use the person's mail"),
        Capability::Chat => ("chat", "use chat networks"),
        _ => return None,
    };
    Some(format!(
        "the capability `{name}` is not possible: this app can't {what}. Take it out of \
         `app.capabilities`, and do without it"
    ))
}
