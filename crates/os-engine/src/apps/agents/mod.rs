//! Agents: what the agents and their helpers do and did, with every step. Each one can be stopped,
//! paused and undone here. The second page has the apps that they build, see [`Builds`], and
//! the third what they changed on copies of the files, see [`Copies`].
//!
//! The OS gives this app the long inputs and outputs of the steps, and only while its window shows.

#[cfg(test)]
mod tests;
mod view;

pub use view::plan;

use os_core::{
    Actor, App, AppState, Capability, Command, Message, OsError, Run, SystemInfo, UiNode, Work, tr,
};
use serde::Serialize;
use serde_json::{Value, json};

use super::builds::{self, Builds};
use super::copies::{self, Copies};
use super::widgets::send;
use super::{AGENTS_ID, HISTORY_ID, patches_only};
use crate::lua::LuaHooks;

const MESSAGES: [&str; 11] = [
    builds::ALL_STEPS,
    "builds",
    "changes",
    "copies",
    "pause",
    "run",
    "runs",
    "show",
    "step",
    "stop",
    "undo",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
#[serde(rename_all = "snake_case")]
enum Page {
    #[default]
    Runs,
    Builds,
    Copies,
}

#[derive(Default)]
pub struct Agents {
    /// The id of the run that the person chose. Without one it is the newest.
    picked: Option<String>,
    /// The step whose details show.
    step: Option<usize>,
    runs: Vec<Run>,
    work: Work,
    has_agent: bool,
    builds: Builds,
    copies: Copies,
    page: Page,
    hooks: LuaHooks,
}

impl App for Agents {
    fn id(&self) -> &str {
        AGENTS_ID
    }

    fn title(&self) -> &str {
        tr("Agents")
    }

    /// Without the steps, which an agent would only read about itself.
    fn state_json(&self) -> Value {
        let run =
            |run: &Run| json!({ "id": run.id, "request": run.request, "outcome": run.outcome });
        let runs: Vec<Value> = self.runs.iter().map(run).collect();
        json!({
            "picked": self.picked,
            "step": self.step,
            "runs": runs,
            "page": self.page,
            "builds": self.builds.state_json(),
            "copies": self.copies.state_json(),
        })
    }

    fn available_messages(&self) -> Vec<String> {
        let all = [&MESSAGES[..], &builds::MESSAGES, &copies::MESSAGES].concat();
        self.hooks.messages(&all, &self.view())
    }

    fn update(&mut self, msg: Message) -> Vec<Command> {
        if let Some(commands) = self.hooks.update(&self.state_json(), &msg) {
            return commands;
        }
        if let Some(page) = opened_page(&msg) {
            // Only the person turns the page, because a click of theirs may already be on its way.
            if msg.actor == Actor::Human {
                if msg.msg_type == builds::ALL_STEPS {
                    let run = match self.page {
                        Page::Copies => self.copies.run(),
                        _ => self.builds.run(),
                    };
                    (self.picked, self.step) = (run, None);
                }
                self.builds.leave();
                self.page = page;
            }
        }
        match (msg.msg_type.as_str(), self.page) {
            ("build_read", _) | (_, Page::Builds) => self.builds.change(&msg).into_iter().collect(),
            (_, Page::Copies) => self.copies.change(&msg),
            (_, Page::Runs) => self.change(&msg).into_iter().collect(),
        }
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
        self.runs.clone_from(&system.runs);
        self.work = system.work.clone();
        self.has_agent = system.agent.is_some();
        self.builds.observe(system);
        self.copies.observe(system);
    }
}

impl Agents {
    /// A message to the page with the runs.
    fn change(&mut self, msg: &Message) -> Option<Command> {
        let id = self.shown().map(|run| run.id.clone());
        let to_run = |name: &str| id.map(|id| send(name, json!({ "arg": id, "id": id })));
        match msg.msg_type.as_str() {
            "run" => {
                let lines = self.lines();
                let run = msg.index("index").and_then(|index| lines.get(index));
                (self.picked, self.step) = (run.map(|(run, _)| run.id.clone()), None);
                None
            }
            // The agent box opens the window with a run.
            "show" => {
                (self.picked, self.step) = (msg.text("run").map(String::from), None);
                None
            }
            // A second click on a step puts its details away.
            "step" => {
                let step = msg.index("index");
                self.step = step.filter(|_| step != self.step);
                None
            }
            "stop" => to_run("os.cancel"),
            "undo" => to_run("os.undo_run"),
            "pause" if self.is_paused() => to_run("os.resume_agent"),
            "pause" => to_run("os.pause_agent"),
            "changes" => self.shown().and_then(|run| run.changed).map(|(from, to)| {
                let show = json!({ "msg_type": "show", "payload": { "from": from, "to": to } });
                let open = json!({ "app": HISTORY_ID, "message": show, "reuse": true });
                send("os.open", open)
            }),
            _ => None,
        }
    }

    /// The run at the right side of the window.
    fn shown(&self) -> Option<&Run> {
        let picked = self.runs.iter().find(|run| Some(&run.id) == self.picked.as_ref());
        picked.or_else(|| self.lines().first().map(|(run, _)| *run))
    }

    /// The newest request first, and the helpers of each below it in the order in which they began.
    /// The number is how deep a run is.
    fn lines(&self) -> Vec<(&Run, u8)> {
        let known = |id: &String| self.runs.iter().any(|run| run.id == *id);
        let requests = self.runs.iter().rev().filter(|run| !run.parent.as_ref().is_some_and(known));
        let with_helpers = requests.flat_map(|request| {
            let helpers = self.helpers(&request.id).map(|helper| (helper, 1));
            std::iter::once((request, 0)).chain(helpers)
        });
        with_helpers.collect()
    }

    fn helpers<'a>(&'a self, id: &'a str) -> impl Iterator<Item = &'a Run> {
        self.runs.iter().filter(move |run| run.parent.as_deref() == Some(id))
    }

    fn is_paused(&self) -> bool {
        self.work.paused.is_some() || self.shown().is_some_and(|run| run.paused)
    }
}

/// The page that a message opens. The agent box opens the window with `show` and what it should show.
fn opened_page(msg: &Message) -> Option<Page> {
    match msg.msg_type.as_str() {
        "builds" => Some(Page::Builds),
        "copies" => Some(Page::Copies),
        "runs" | builds::ALL_STEPS => Some(Page::Runs),
        "show" if msg.text("build").is_some() => Some(Page::Builds),
        "show" if msg.text("copy").is_some() => Some(Page::Copies),
        "show" => Some(Page::Runs),
        _ => None,
    }
}
