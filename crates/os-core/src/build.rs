//! An app that an agent makes in the background, from the first plan until the person installs it.

use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::app::Capability;
use crate::foreign::Source;
use crate::package::May;
use crate::ui::{IconName, UiNode};

/// Lays out a window in the size that it asks for, and says in words what the person could not see or
/// reach, such as `the button "Delete" is cut off at the right`.
pub type FitCheck = Arc<dyn Fn(&UiNode) -> Vec<String> + Send + Sync>;

/// What the person can know about a build without reading its code. The code itself comes with
/// [`crate::Command::ReadBuild`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Build {
    /// Safe as the name of a file, such as `trip-planner`.
    pub id: String,
    /// The app's own title and icon, once it has them.
    pub title: String,
    pub icon: IconName,
    /// What the person asked for, in the words of whoever started the build.
    pub goal: String,
    pub state: BuildState,
    /// The files with code, without the tests and the samples.
    pub parts: Vec<BuildPart>,
    /// The result of the last check. `None` when the code has changed since then.
    pub checks: Option<Checks>,
    /// What the app wants to be allowed to do. Known after a check.
    pub capabilities: Vec<Capability>,
    /// The tools of outside services that it wants to use.
    #[serde(default)]
    pub services: Vec<String>,
    /// The only folders and websites that it wants to use, see [`May`].
    #[serde(default)]
    pub folders: Vec<String>,
    #[serde(default)]
    pub sites: Vec<String>,
    /// What the agent says about the finished app.
    pub summary: String,
    /// The app in the drawer that this is a new version of.
    pub replaces: Option<String>,
    /// Grows with every change of the code. Who installs an app names the version that they saw.
    pub version: u64,
    /// The last version that was ready. A change that comes to nothing doesn't take that away.
    #[serde(default)]
    pub finished: Option<u64>,
    /// What its agents read that is not from the person.
    #[serde(default)]
    pub foreign: Vec<Source>,
    /// The [`crate::Run`] that the app does again. `None` when somebody only asked for the app.
    #[serde(default)]
    pub from_run: Option<String>,
    /// The latest run of the agent for it. Its plan and its steps say how far the build is.
    pub run: Option<String>,
    /// When it last changed.
    pub at_ms: u64,
}

impl Build {
    /// All that it wants to be allowed to do.
    pub fn may(&self) -> May {
        May {
            capabilities: self.capabilities.clone(),
            services: self.services.clone(),
            folders: self.folders.clone(),
            sites: self.sites.clone(),
        }
    }

    pub fn set_may(&mut self, may: May) {
        May {
            capabilities: self.capabilities,
            services: self.services,
            folders: self.folders,
            sites: self.sites,
        } = may;
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum BuildState {
    Working,
    /// All checks passed, and the agent says that it is done. Only now can the person install it.
    Ready,
    /// The agent ended without a finished app. It can go on.
    Stopped {
        why: String,
    },
    /// It is in the drawer under this name.
    Installed {
        app: String,
    },
}

/// One file with code. Without lines, the agent has planned it and not written it yet.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BuildPart {
    pub name: String,
    pub lines: usize,
}

/// What came out when the app ran with its tests.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Checks {
    /// How many of the agent's tests passed.
    pub passed: usize,
    /// What went wrong, one entry for each problem. Empty when the app is fine.
    pub problems: Vec<String>,
    /// The files that the app writes just as the task did that it is made from.
    #[serde(default)]
    pub same_as_task: Vec<String>,
}
