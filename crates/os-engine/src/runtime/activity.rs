//! What the activity monitor shows: how busy the computer is, and what can be stopped.

use os_core::{Command, Work, WorkItem, WorkKind};

use super::Runtime;
use crate::apps::ACTIVITY_ID;
use crate::effects::Request;

/// How often the computer is measured, and how many readings are kept: two minutes.
const PAUSE_MS: u64 = 2000;
const MAX_READINGS: usize = 60;

impl Runtime {
    /// Measures the computer while somebody looks at the numbers. A new reading changes the screen,
    /// so without such a window there must be none.
    pub(super) fn take_reading(&mut self) {
        let is_seen = |window: &crate::desktop::Window| {
            window.app_id == ACTIVITY_ID && window.source.is_none() && !window.place.minimized
        };
        let now = (self.clock)();
        if now < self.next_reading_ms || !self.windows.iter().any(is_seen) {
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

    /// What the agent and the shell do now.
    pub(crate) fn work(&self) -> Work {
        let commands = self.programs.iter().map(|program| {
            let Request { window_id, command, ticket, .. } = &program.request;
            let what = match command {
                Command::RunShell { command, .. } => command.clone(),
                _ => String::new(),
            };
            let title = self.app(window_id).map_or("SalmOS", |app| app.title());
            let by = if ticket.is_some() { "The agent" } else { title };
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
