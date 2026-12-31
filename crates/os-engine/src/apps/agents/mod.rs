//! Agents: what the agents and their helpers do and did, with every step. Each one can be stopped,
//! paused and undone here. The second page has the apps that they build, see [`Builds`], and
//! the third what they changed on copies of the files, see [`Copies`].
//!
//! The OS gives this app the long inputs and outputs of the steps, and only while its window shows.

// Only this app shows builds and copies, so their pages live inside it. The builds themselves are in
// `crate::builds`.
mod builds;
mod copies;
#[cfg(test)]
mod tests;
mod view;
mod works;

pub use view::plan;

use os_core::{
    Actor, App, AppState, Capability, Command, Message, OsError, PartNames, Run, SystemInfo,
    UiNode, Work, tr,
};
use serde::Serialize;
use serde_json::{Value, json};

use builds::Builds;
use copies::Copies;
use works::Works;

use super::widgets::{open_app, send};
use super::{AGENTS_ID, HISTORY_ID, patches_only};
use crate::desktop::SHOWN;
use crate::lua::LuaHooks;
use crate::runtime::matters::WORK_PART;

const MESSAGES: [&str; 17] = [
    builds::ALL_STEPS,
    builds::THE_TASK,
    "builds",
    "changes",
    "copies",
    "make",
    "make_app",
    "pause",
    "run",
    "runs",
    "see_app",
    "show",
    "step",
    "stop",
    "undo",
    "wish",
    "works",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
#[serde(rename_all = "snake_case")]
enum Page {
    #[default]
    Runs,
    Builds,
    Copies,
    Works,
}

#[derive(Default)]
pub struct Agents {
    /// The id of the run that the person chose. Without one it is the newest.
    picked: Option<String>,
    /// The step whose details show.
    step: Option<usize>,
    /// The person makes an app from this run, and writes what should be different each time.
    making: Option<Making>,
    runs: Vec<Run>,
    work: Work,
    has_agent: bool,
    builds: Builds,
    copies: Copies,
    works: Works,
    page: Page,
    hooks: LuaHooks,
}

struct Making {
    run: String,
    wish: String,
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
        // The agent looks at the parts of the window that it makes, and has no use for all the rest there.
        if self.works.is_part() {
            return self.works.state_json();
        }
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
            "work": self.works.state_json(),
        })
    }

    fn available_messages(&self) -> Vec<String> {
        let all = [&MESSAGES[..], &builds::MESSAGES, &copies::MESSAGES, &works::MESSAGES].concat();
        self.hooks.messages(&all, &self.view())
    }

    fn update(&mut self, msg: Message) -> Vec<Command> {
        if let Some(commands) = self.hooks.update(&self.state_json(), &msg) {
            return commands;
        }
        if msg.msg_type == SHOWN && msg.actor == Actor::System {
            self.works.be_part(&msg);
            return Vec::new();
        }
        if self.works.is_part() {
            return self.works.handle(&msg).into_iter().collect();
        }
        if let Some(page) = opened_page(&msg) {
            // Only the person turns the page, because a click of theirs may already be on its way.
            if msg.actor.is_owner() {
                match (msg.msg_type.as_str(), self.page) {
                    (builds::ALL_STEPS, Page::Copies) => {
                        (self.picked, self.step) = (self.copies.run(), None);
                    }
                    (builds::ALL_STEPS, _) => (self.picked, self.step) = (self.builds.run(), None),
                    (builds::THE_TASK, _) => (self.picked, self.step) = (self.builds.task(), None),
                    _ => {}
                }
                self.builds.leave();
                self.page = page;
            }
        }
        match (msg.msg_type.as_str(), self.page) {
            ("build_read", _) | (_, Page::Builds) => self.builds.handle(&msg).into_iter().collect(),
            (_, Page::Copies) => self.copies.handle(&msg),
            (_, Page::Works) => self.works.handle(&msg).into_iter().collect(),
            (_, Page::Runs) => self.handle(&msg).into_iter().collect(),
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
        self.works.observe(system);
    }

    fn parts(&self) -> PartNames {
        let show = "\"\" for the work that this window was made for";
        PartNames::from([(WORK_PART.into(), show.into())])
    }

    /// The message `part` follows.
    fn view_as(&mut self, _name: &str) -> Result<(), OsError> {
        Ok(())
    }

    /// How many works need the person.
    fn news(&self) -> usize {
        self.works.needy()
    }
}

impl Agents {
    /// A message to the page with the runs.
    fn handle(&mut self, msg: &Message) -> Option<Command> {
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
            "make" | "make_app" | "see_app" | "wish" if msg.actor.is_owner() => self.make_app(msg),
            "stop" => to_run("os.cancel"),
            "undo" => to_run("os.undo_run"),
            "pause" if self.is_paused() => to_run("os.resume_agent"),
            "pause" => to_run("os.pause_agent"),
            "changes" => self.shown().and_then(|run| run.changed).map(|(from, to)| {
                open_app(HISTORY_ID, "show", json!({ "from": from, "to": to }), true)
            }),
            _ => None,
        }
    }

    /// The person wants an app that does the same as the chosen run. Below the button they can say what
    /// should be different each time.
    fn make_app(&mut self, msg: &Message) -> Option<Command> {
        let run = self.shown()?;
        let (id, can_make) = (run.id.clone(), self.can_make(run));
        match msg.msg_type.as_str() {
            "see_app" => {
                let show = json!({ "build": run.build.as_ref()? });
                self.page = Page::Builds;
                return self.builds.handle(&Message::new(Actor::Human, AGENTS_ID, "show", show));
            }
            "make_app" if self.making(&id).is_some() => self.making = None,
            "make_app" if can_make => {
                self.making = Some(Making { run: id, wish: String::new() });
            }
            "wish" => {
                let making = self.making.as_mut().filter(|making| making.run == id)?;
                making.wish = msg.text("value")?.into();
                if msg.payload.get("submit").is_some() {
                    return self.order_app();
                }
            }
            "make" => return self.order_app(),
            _ => {}
        }
        None
    }

    fn order_app(&mut self) -> Option<Command> {
        let id = self.shown().filter(|run| self.can_make(run))?.id.clone();
        let Making { run, wish } = self.making.take().filter(|making| making.run == id)?;
        Some(send("os.build", json!({ "run": run, "goal": wish.trim() })))
    }

    fn can_make(&self, run: &Run) -> bool {
        self.has_agent && run.build.is_none() && run.can_be_app()
    }

    /// What the person has written so far, if they make an app from this run.
    fn making(&self, run: &str) -> Option<&Making> {
        self.making.as_ref().filter(|making| making.run == run)
    }

    /// The run at the right side of the window.
    fn shown(&self) -> Option<&Run> {
        let picked = self.runs.iter().find(|run| Some(&run.id) == self.picked.as_ref());
        picked.or_else(|| self.lines().first().map(|(run, _)| *run))
    }

    /// The newest request first, and the helpers of each below it in the order in which they began.
    /// The number is how deep a run is.
    fn lines(&self) -> Vec<(&Run, u8)> {
        let mut lines = Vec::new();
        for request in self.runs.iter().rev() {
            // A helper stands below the run that started it, as long as that one is in the list.
            let is_known = |id: &String| self.runs.iter().any(|run| run.id == *id);
            if request.parent.as_ref().is_some_and(is_known) {
                continue;
            }
            lines.push((request, 0));
            for helper in self.helpers(&request.id) {
                lines.push((helper, 1));
            }
        }
        lines
    }

    /// The runs that this run started, in the order in which they began.
    fn helpers(&self, id: &str) -> Vec<&Run> {
        let mut helpers = Vec::new();
        for run in &self.runs {
            if run.parent.as_deref() == Some(id) {
                helpers.push(run);
            }
        }
        helpers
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
        "works" => Some(Page::Works),
        "runs" | builds::ALL_STEPS | builds::THE_TASK => Some(Page::Runs),
        "show" if msg.text("build").is_some() => Some(Page::Builds),
        "show" if msg.text("copy").is_some() => Some(Page::Copies),
        "show" => Some(Page::Runs),
        _ => None,
    }
}
