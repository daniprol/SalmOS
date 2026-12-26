//! What the activity monitor shows: how busy the computer is, and what can be stopped.

use os_core::{Command, Work, WorkItem, WorkKind, tr};

use super::Runtime;
use crate::apps::{ACTIVITY_ID, AGENTS_ID};
use crate::effects::Request;

/// How often the computer is measured, and how many readings are kept: two minutes.
const PAUSE_MS: u64 = 2000;
const MAX_READINGS: usize = 60;

impl Runtime {
    /// Measures the computer while somebody looks at the numbers. A new reading changes the screen,
    /// so without such a window there must be none.
    pub(super) fn take_reading(&mut self) {
        let now = (self.clock)();
        if now < self.next_reading_ms || !self.is_on_screen(ACTIVITY_ID) {
            return;
        }
        let Some(reading) = self.gauge.as_mut().and_then(|gauge| gauge()) else { return };
        self.next_reading_ms = now + PAUSE_MS;
        self.readings.push_back(reading);
        if self.readings.len() > MAX_READINGS {
            self.readings.pop_front();
        }
        self.version += 1;
    }

    /// The app Agents says how long everything takes, so while an agent works the screen changes
    /// every second.
    pub(super) fn show_time(&mut self) {
        let second = (self.clock)() / 1000;
        let is_due = second != self.shown_second && self.is_on_screen(AGENTS_ID);
        if is_due && self.agent_status().working().is_some() {
            self.shown_second = second;
            self.version += 1;
        }
    }

    /// Whether the window of a built-in app is there and not minimized.
    pub(crate) fn is_on_screen(&self, app_id: &str) -> bool {
        self.windows.iter().any(|window| {
            window.app_id == app_id && window.source.is_none() && !window.place.minimized
        })
    }

    /// What the agent and the shell do now.
    pub(crate) fn work(&self) -> Work {
        let commands = self.programs.iter().map(|program| {
            let Request { window_id, command, ticket, .. } = &program.request;
            let what = match command {
                Command::RunShell { command, .. } => command.clone(),
                _ => String::new(),
            };
            let title = self.app(window_id).map_or("SalmOS", |app| app.title());
            let by = if ticket.is_some() { tr("The agent") } else { title };
            WorkItem {
                kind: WorkKind::Command,
                id: program.id.to_string(),
                what,
                by: by.into(),
                since_ms: Some(program.since_ms),
            }
        });
        let items = self.agent_work().into_iter().chain(commands).collect();
        Work { now_ms: (self.clock)(), paused: self.agent_status().paused, items }
    }
}
