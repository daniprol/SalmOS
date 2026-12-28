//! Which apps have the mark "Checked by SalmOS", see [`os_core::checks`].
//!
//! The server gives all marks at once, and this computer looks for an app in them by itself. So nobody learns which
//! apps the person has or looks at. Without the server everything works as usual, with the marks from last time.

use os_core::{Check, OsError};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::jobs::JobResult;
use crate::runtime::Runtime;

/// Where the store keeps [`Checks`].
const CHECKS: &str = "checks";
/// Whoever looks at many apps in a row asks once.
const PAUSE_MS: u64 = 60 * 1000;

#[derive(Default, Serialize, Deserialize)]
pub(crate) struct Checks {
    /// Whose marks these are.
    server: String,
    list: Vec<Check>,
    #[serde(skip)]
    asked_ms: u64,
}

impl Runtime {
    pub(crate) fn load_checks(&mut self) -> Result<(), OsError> {
        let known = self.store.value(CHECKS)?;
        self.checks = known.and_then(|it| serde_json::from_value(it).ok()).unwrap_or_default();
        Ok(())
    }

    /// `None` as long as the server that is set now said nothing.
    pub(crate) fn checked_apps(&self) -> Option<Vec<Check>> {
        let Checks { server, list, .. } = &self.checks;
        let is_known = !server.is_empty() && *server == self.settings.online.server;
        is_known.then(|| list.clone())
    }

    /// Asks for the marks when the person looks at apps of others. Nobody waits for the answer.
    pub(crate) fn look_for_checks(&mut self) {
        let now = (self.clock)();
        if now < self.checks.asked_ms.saturating_add(PAUSE_MS) {
            return;
        }
        self.checks.asked_ms = now;
        self.read_checks();
        // Whether the person may give the mark too.
        self.look_at_account();
    }

    /// Asks at once, such as when the person just gave a mark.
    pub(crate) fn read_checks(&mut self) {
        let Some(ask) = self.online.as_ref().map(|online| online.checks.clone()) else { return };
        let server = self.settings.online.server.clone();
        self.jobs.spawn(
            move || ask(()),
            move |list| JobResult::Checks { server, list: list.ok().and_then(Result::ok) },
        );
    }

    pub(crate) fn keep_checks(&mut self, server: String, list: Option<Vec<Check>>) {
        let Some(list) = list else { return };
        (self.checks.server, self.checks.list) = (server, list);
        self.version += 1;
        let kept = self.store.set_value(CHECKS, &json!(self.checks));
        self.show_problem(kept);
    }
}
