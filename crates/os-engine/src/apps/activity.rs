//! Activity: how busy the computer is, how much of that is SalmOS, and everything that runs. What runs
//! can be stopped here, and the agent can be paused.
//!
//! The numbers come from the OS through `observe`, which measures only while this window is open.

use std::fmt::Display;

use os_core::{
    App, AppState, Capability, ChartKind, Command, IconName, Message, OsError, Reading, Share,
    SystemInfo, TextStyle, Tone, UiNode, Work, WorkItem, WorkKind, tr, tr_with,
};
use serde_json::{Value, json};

use super::widgets::{column, dim, note, page, row, scroll, send, shorten, table, text};
use super::{ACTIVITY_ID, patches_only};
use crate::lua::LuaHooks;

const MEGABYTE: f64 = 1e6;
const GIGABYTE: f64 = 1e9;
const MAX_LINE: usize = 60;

#[derive(Default)]
pub struct Activity {
    /// The id of the selected line.
    picked: Option<String>,
    work: Work,
    readings: Vec<Reading>,
    has_agent: bool,
    hooks: LuaHooks,
}

impl App for Activity {
    fn id(&self) -> &str {
        ACTIVITY_ID
    }

    fn title(&self) -> &str {
        tr("Activity")
    }

    fn state_json(&self) -> Value {
        json!({ "picked": self.picked, "now": self.readings.last(), "work": self.work })
    }

    fn available_messages(&self) -> Vec<String> {
        self.hooks.messages(&["pause", "pick", "stop"], &self.view())
    }

    fn update(&mut self, msg: Message) -> Vec<Command> {
        if let Some(commands) = self.hooks.update(&self.state_json(), &msg) {
            return commands;
        }
        let command = match msg.msg_type.as_str() {
            "pause" if self.work.paused.is_some() => Some(send("os.resume_agent", json!({}))),
            "pause" => Some(send("os.pause_agent", json!({}))),
            "pick" => {
                let item = msg.index("index").and_then(|index| self.work.items.get(index));
                self.picked = item.map(|item| item.id.clone());
                None
            }
            "stop" => self.selected().and_then(|index| self.work.items.get(index)).map(stop),
            _ => None,
        };
        command.into_iter().collect()
    }

    fn view(&self) -> UiNode {
        self.hooks.view(&self.state_json(), self.default_view())
    }

    fn apply_lua_patch(&mut self, lua_code: &str) -> Result<(), OsError> {
        self.hooks.apply(lua_code, &self.state_json(), &self.default_view())
    }

    fn snapshot(&self) -> AppState {
        patches_only(&self.hooks)
    }

    fn restore(&mut self, state: &AppState) -> Result<(), OsError> {
        self.hooks.restore(&state.patches)
    }

    fn capabilities(&self) -> Vec<Capability> {
        vec![Capability::Desktop]
    }

    fn observe(&mut self, system: &SystemInfo) {
        self.work = system.work.clone();
        self.readings.clone_from(&system.readings);
        self.has_agent = system.agent.is_some();
    }
}

fn stop(item: &WorkItem) -> Command {
    match item.kind {
        WorkKind::Request | WorkKind::Scheduled => send("os.cancel", json!({ "id": item.id })),
        WorkKind::Command => send("os.stop", json!({ "id": item.id })),
    }
}

impl Activity {
    /// The selected line. Something else that starts or ends must not move the selection, or Stop
    /// would hit the wrong one.
    fn selected(&self) -> Option<usize> {
        self.work.items.iter().position(|item| Some(&item.id) == self.picked.as_ref())
    }

    fn default_view(&self) -> UiNode {
        let gap = Some(28);
        let meters = UiNode::Grid {
            cols: 3,
            gap,
            children: vec![self.processor(), self.memory(), self.disk()],
            least: None,
        };
        let running = match self.work.items.len() {
            0 => tr("Nothing is running").into(),
            1 => tr("1 thing is running").into(),
            count => tr_with("{count} things are running", &[("count", &count)]),
        };
        let status = [Some(running), self.total()].into_iter().flatten().collect::<Vec<_>>();
        let tables = scroll("tables", vec![self.own(), self.running()]);
        let parts = vec![self.toolbar(), meters, tables, dim(status.join(" · "))];
        page(tr("Activity"), 720, 560, parts)
    }

    fn toolbar(&self) -> UiNode {
        let is_agent = |item: &WorkItem| item.kind != WorkKind::Command;
        let (icon, tip, status) = match &self.work.paused {
            Some(reason) => (IconName::Play, tr("Let the agent go on"), reason.as_str()),
            None if !self.has_agent => (IconName::Pause, "", tr("No agent is connected")),
            None if self.work.items.iter().any(is_agent) => {
                (IconName::Pause, tr("Pause the agent"), tr("The agent is working"))
            }
            None => (IconName::Pause, tr("Pause the agent"), tr("The agent has nothing to do")),
        };
        row(vec![
            UiNode::icon_button("pause", icon, tip, self.has_agent),
            UiNode::icon_button(
                "stop",
                IconName::Stop,
                tr("Stop the selected work"),
                self.selected().is_some(),
            ),
            note(status),
        ])
    }

    fn processor(&self) -> UiNode {
        let now = self.readings.last();
        let percent = now.map(|now| format!("{:.0} %", now.processor));
        let processors = now.map(|now| match now.processors {
            1 => tr("1 core").into(),
            count => tr_with("{count} cores", &[("count", &count)]),
        });
        let values = self.readings.iter().map(|reading| f64::from(reading.processor));
        meter(tr("Processor"), percent, processors, values.collect())
    }

    fn memory(&self) -> UiNode {
        self.storage(tr("Memory"), |reading| (reading.memory_used, reading.memory_total))
    }

    fn disk(&self) -> UiNode {
        self.storage(tr("Disk"), |reading| (reading.disk_used, reading.disk_total))
    }

    /// `part` returns what is used and all there is.
    fn storage(&self, name: &str, part: fn(&Reading) -> (u64, u64)) -> UiNode {
        let now = self.readings.last().map(part).filter(|(_, total)| *total > 0);
        let used = now.map(|(used, _)| gigabytes(used));
        let total = now.map(|(_, total)| tr_with("of {size}", &[("size", &gigabytes(total))]));
        let percent = |(used, total): (u64, u64)| used as f64 / total.max(1) as f64 * 100.0;
        meter(name, used, total, self.readings.iter().map(part).map(percent).collect())
    }

    /// SalmOS itself, and the programs that it started.
    fn own(&self) -> UiNode {
        let own = self.readings.last().map(|now| now.own);
        let parts = [
            (IconName::Computer, "SalmOS", own.map(|own| own.salmos)),
            (IconName::Globe, tr("Browser"), own.and_then(|own| own.browser)),
            (IconName::Terminal, tr("Commands and other programs"), own.and_then(|own| own.others)),
        ];
        let there = parts.into_iter().filter_map(|(icon, name, share)| {
            let Share { processor, memory } = share?;
            Some((icon, vec![name.into(), percent(processor), megabytes(memory)]))
        });
        let (icons, rows) = there.unzip();
        table("own", &[tr("Used by SalmOS"), tr("Processor"), tr("Memory")], rows, icons, None)
    }

    fn total(&self) -> Option<String> {
        let Share { processor, memory } = self.readings.last()?.own.total();
        let values: [(&str, &dyn Display); 2] =
            [("processor", &percent(processor)), ("memory", &megabytes(memory))];
        Some(tr_with("SalmOS uses {processor} of the processor and {memory}", &values))
    }

    fn running(&self) -> UiNode {
        let Work { items, now_ms, paused } = &self.work;
        let line = |item: &WorkItem| {
            let first = item.what.lines().next().unwrap_or_default();
            let what = match item.kind {
                WorkKind::Request => format!("“{}”", shorten(first, MAX_LINE)),
                _ => shorten(first, MAX_LINE),
            };
            let since = match item.since_ms {
                None if paused.is_some() => tr("waits until you go on").into(),
                None => tr("waits for its turn").into(),
                Some(since) => duration(now_ms.saturating_sub(since)),
            };
            vec![what, item.by.clone(), since]
        };
        let icon = |item: &WorkItem| match item.kind {
            WorkKind::Request => IconName::Agent,
            WorkKind::Scheduled => IconName::Calendar,
            WorkKind::Command => IconName::Terminal,
        };
        let headers = [tr("Running now"), tr("Started by"), tr("Since")];
        let rows = items.iter().map(line).collect();
        table("pick", &headers, rows, items.iter().map(icon).collect(), self.selected())
    }
}

/// A number and the last two minutes of it, in percent. The first number takes a moment.
fn meter(name: &str, now: Option<String>, more: Option<String>, values: Vec<f64>) -> UiNode {
    let labels = vec![tr("2 min ago").into(), tr("now").into()];
    let mut children = column(vec![
        row(vec![dim(name), note(more.unwrap_or_default())]),
        text(now.unwrap_or_else(|| "…".into()), TextStyle::Heading),
        UiNode::Chart {
            kind: ChartKind::Line,
            values,
            labels,
            max: Some(100.0),
            limit: None,
            id: String::new(),
            series: Vec::new(),
            tone: Tone::Neutral,
            h: None,
        },
    ]);
    if let UiNode::Column { gap, .. } = &mut children {
        *gap = Some(6);
    }
    children
}

/// Such as `0.4 %`, and `42 %` for a large number.
fn percent(part: f32) -> String {
    if part < 10.0 { format!("{part:.1} %") } else { format!("{part:.0} %") }
}

/// Such as `212 MB`, and gigabytes for a large number.
fn megabytes(bytes: u64) -> String {
    match bytes as f64 / MEGABYTE {
        count if count < 999.5 => format!("{count:.0} MB"),
        _ => gigabytes(bytes),
    }
}

/// Such as `6.1 GB`, and `212 GB` for a large number.
fn gigabytes(bytes: u64) -> String {
    let count = bytes as f64 / GIGABYTE;
    if count < 20.0 { format!("{count:.1} GB") } else { format!("{count:.0} GB") }
}

/// Such as `12 s` or `1 min 40 s`.
fn duration(ms: u64) -> String {
    match (ms / 60_000, ms / 1000 % 60) {
        (0, seconds) => format!("{seconds} s"),
        (minutes, seconds) => format!("{minutes} min {seconds} s"),
    }
}
