//! Starts the app of a build without a desktop, uses every widget once, and runs its tests.

use std::path::Path;

use os_core::{Capability, FitCheck, IconName, UiNode};

use super::code::Files;

/// What came out.
#[derive(Debug, Clone, PartialEq)]
pub struct Report {
    /// How many tests passed.
    pub passed: usize,
    /// What went wrong, in words that help an agent to repair it. Empty when the app is fine.
    pub problems: Vec<String>,
    /// What the app says about itself. `None` when it doesn't start.
    pub about: Option<About>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct About {
    pub title: String,
    pub icon: IconName,
    pub capabilities: Vec<Capability>,
    /// The first thing that the person sees.
    pub view: UiNode,
}

/// Runs everything. It takes up to a few seconds, so it belongs on a background thread. `folder` is
/// for this run alone, and is deleted at the end. `fits` finds what is cut off in a view.
pub fn check_app(_id: &str, _files: &Files, _folder: &Path, _fits: Option<&FitCheck>) -> Report {
    Report { passed: 0, problems: vec!["there are no checks yet".into()], about: None }
}
