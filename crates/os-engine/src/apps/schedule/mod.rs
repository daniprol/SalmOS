//! Scheduled: what the agent does at a certain time. The tasks at the left, the selected one at the
//! right.
//!
//! The tasks belong to the OS, in [`crate::runtime::schedule`]. The app sees them through `observe`
//! and changes them with messages. What the person writes is a [`Draft`] for a second, and then it
//! saves itself. Only a new task has a button, because from then on the agent works by itself.

mod draft;

use std::collections::BTreeMap;

use os_core::Outcome;
use os_core::{
    App, AppState, ButtonKind, Capability, Command, IconName, Message, OsError, Plan, Repeat,
    ScheduledTask, SystemInfo, TextStyle, UiNode, tr, tr_with,
};
use serde::Serialize;
use serde_json::{Value, json};

use super::widgets::{dim, note, page, row, scroll, send, shorten, split, table, text};
use super::{SCHEDULE_ID, patches_only};
use crate::lua::{LuaHooks, short_times};
use draft::Draft;

const SAVE_AFTER_MS: u64 = 1000;
const MAX_TASK: usize = 30;

#[derive(Default)]
pub struct Scheduled {
    model: Model,
    tasks: Vec<ScheduledTask>,
    /// The words for every moment in `tasks`.
    times: BTreeMap<u64, String>,
    has_agent: bool,
    hooks: LuaHooks,
}

#[derive(Default, Serialize)]
struct Model {
    /// The selected task. The first one when there is no such task.
    picked: Option<u64>,
    /// What is not saved yet, or a new task.
    draft: Option<Draft>,
    /// The task whose delete button was pressed once.
    deleting: Option<u64>,
}

impl App for Scheduled {
    fn id(&self) -> &str {
        SCHEDULE_ID
    }

    fn title(&self) -> &str {
        tr("Scheduled")
    }

    fn state_json(&self) -> Value {
        let Model { picked, draft, .. } = &self.model;
        json!({ "picked": picked, "draft": draft, "tasks": self.tasks })
    }

    fn available_messages(&self) -> Vec<String> {
        let names = [
            "new", "pick", "prompt", "repeat", "day", "time", "add", "cancel", "switch", "run",
            "delete", "save", "closing",
        ];
        self.hooks.messages(&names, &self.view())
    }

    fn update(&mut self, msg: Message) -> Vec<Command> {
        if let Some(commands) = self.hooks.update(&self.state_json(), &msg) {
            return commands;
        }
        self.handle(&msg).into_iter().collect()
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
        self.has_agent = system.agent.is_some();
        self.tasks.clone_from(&system.schedule);
        let last = self.tasks.iter().filter_map(|task| task.last.as_ref()).map(|last| last.at_ms);
        let next = self.tasks.iter().filter_map(|task| task.next_ms);
        let moments: Vec<u64> = next.chain(last).collect();
        let times = short_times(&moments, system.work.now_ms).unwrap_or_default();
        self.times = moments.into_iter().zip(times).collect();
    }
}

impl Scheduled {
    fn handle(&mut self, msg: &Message) -> Option<Command> {
        let deleting = self.model.deleting.take();
        let selected = self.selected().map(|task| task.id);
        match msg.msg_type.as_str() {
            "new" => {
                let saved = self.save();
                let plan = Plan { repeat: Repeat::Daily, time: "08:00".into(), ..Plan::default() };
                self.model.draft = Some(Draft { id: None, plan });
                return saved;
            }
            "pick" => {
                let saved = self.save();
                self.model.draft = None;
                let task = msg.index("index").and_then(|index| self.tasks.get(index));
                self.model.picked = task.map(|task| task.id);
                return saved;
            }
            "cancel" => self.model.draft = None,
            "add" => {
                let Draft { plan, .. } = self.model.draft.take_if(|it| it.is_complete())?;
                // It becomes the last one, with a number that is not known yet.
                self.model.picked = Some(u64::MAX);
                return Some(send("os.schedule", json!(plan)));
            }
            "save" | "closing" => return self.save(),
            "switch" => {
                let checked = msg.payload.get("checked")?;
                let payload = json!({ "id": selected?, "checked": checked });
                return Some(send("os.schedule_switch", payload));
            }
            "run" => return Some(send("os.run_scheduled", json!({ "id": selected? }))),
            // There is no undo for this, so it takes a second click.
            "delete" if deleting.is_some() && deleting == selected => {
                self.model.draft = None;
                return Some(send("os.unschedule", json!({ "id": selected? })));
            }
            "delete" => self.model.deleting = selected,
            _ => return self.edit(msg),
        }
        None
    }

    /// Something in the form changed.
    fn edit(&mut self, msg: &Message) -> Option<Command> {
        let is_waiting = self.model.draft.is_some();
        let mut draft = match self.model.draft.take() {
            Some(draft) => draft,
            None => self.selected().map(|it| Draft { id: Some(it.id), plan: it.plan.clone() })?,
        };
        draft.edit(msg);
        let saves_itself = draft.id.is_some() && !is_waiting;
        self.model.draft = Some(draft);
        saves_itself.then(|| Command::Schedule {
            delay_ms: SAVE_AFTER_MS,
            msg_type: "save".into(),
            payload: json!({}),
        })
    }

    /// Saves the changes to a task. What makes no sense yet, such as half a time, stays a draft.
    fn save(&mut self) -> Option<Command> {
        let draft = self.model.draft.take_if(|it| it.id.is_some() && it.is_complete())?;
        let mut payload = json!(draft.plan);
        payload["id"] = json!(draft.id);
        Some(send("os.schedule", payload))
    }

    /// The task at the right. While a new one is written there is none.
    fn selected(&self) -> Option<&ScheduledTask> {
        match (&self.model.draft, self.model.picked) {
            (Some(Draft { id: None, .. }), _) => None,
            (_, Some(u64::MAX)) => self.tasks.last(),
            (_, picked) => {
                let picked = self.tasks.iter().find(|task| Some(task.id) == picked);
                picked.or_else(|| self.tasks.first())
            }
        }
    }

    fn default_view(&self) -> UiNode {
        let form = match (&self.model.draft, self.selected()) {
            (Some(draft @ Draft { id: None, .. }), _) => self.new_task(draft),
            (_, Some(task)) => self.task(task),
            (_, None) => welcome(),
        };
        let content = split(0.5, self.list(), scroll("about", form));
        page(tr("Scheduled"), 780, 460, vec![self.toolbar(), content, dim(self.status())])
    }

    fn toolbar(&self) -> UiNode {
        let has_task = self.selected().is_some();
        let next = self.tasks.iter().filter(|task| task.next_ms.is_some());
        let next = next.min_by_key(|task| task.next_ms);
        let words = next.map(|it| tr_with("Next: {when}", &[("when", &self.time(it.next_ms))]));
        row(vec![
            UiNode::icon_button("new", IconName::Plus, tr("New task"), true),
            UiNode::icon_button(
                "run",
                IconName::Play,
                tr("Run it now"),
                has_task && self.has_agent,
            ),
            UiNode::icon_button("delete", IconName::Trash, tr("Delete"), has_task),
            note(words.unwrap_or_default()),
        ])
    }

    fn list(&self) -> UiNode {
        let line = |task: &ScheduledTask| {
            let next = if task.on { self.time(task.next_ms) } else { tr("Off") };
            vec![name(&task.plan), draft::how_often(&task.plan), next.into()]
        };
        let icon =
            |task: &ScheduledTask| if task.on { IconName::Calendar } else { IconName::Pause };
        let selected = self.selected().map(|task| task.id);
        let selected = self.tasks.iter().position(|task| Some(task.id) == selected);
        let icons = self.tasks.iter().map(icon).collect();
        let rows = self.tasks.iter().map(line).collect();
        table("pick", &[tr("Task"), tr("When"), tr("Next")], rows, icons, selected)
    }

    fn new_task(&self, draft: &Draft) -> Vec<UiNode> {
        let mut children = vec![text(tr("New task"), TextStyle::Heading)];
        children.extend(draft.view());
        let mut add = UiNode::button("add", tr("Add"), ButtonKind::Primary);
        if let UiNode::Button { disabled, .. } = &mut add {
            *disabled = !draft.is_complete();
        }
        let cancel = UiNode::button("cancel", tr("Cancel"), ButtonKind::Normal);
        children.extend([
            row(vec![add, cancel]),
            dim(tr("What needs your permission waits until you are back.")),
        ]);
        children
    }

    fn task(&self, task: &ScheduledTask) -> Vec<UiNode> {
        let saved = Draft { id: Some(task.id), plan: task.plan.clone() };
        let draft = self.model.draft.as_ref().unwrap_or(&saved);
        let switch = UiNode::Checkbox {
            id: "switch".into(),
            label: tr("On").into(),
            checked: task.on,
            done_style: false,
        };
        let title = text(task.plan.when(), TextStyle::Heading);
        let mut children = vec![row(vec![title, switch])];
        children.extend(draft.view());
        if let Some(last) = &task.last {
            let words = match &last.outcome {
                Outcome::Waiting | Outcome::Working => tr("The agent has it now").into(),
                Outcome::Done if last.reply.is_empty() => tr("Done").into(),
                Outcome::Done => last.reply.clone(),
                Outcome::Stopped => tr("It was stopped").into(),
                Outcome::Failed(reason) => tr_with("It failed: {reason}", &[("reason", &reason)]),
            };
            children.extend([
                UiNode::Separator,
                dim(tr_with("Last time: {when}", &[("when", &self.time(Some(last.at_ms)))])),
                text(words, TextStyle::Normal),
            ]);
        }
        children
    }

    fn status(&self) -> String {
        if self.model.deleting.is_some() {
            return tr("Press Delete once more, because this can't be undone").into();
        }
        if !self.has_agent {
            return tr(
                "No agent is connected, so these can't run. Settings says how to connect one",
            )
            .into();
        }
        match self.tasks.len() {
            1 => tr("1 task. It runs while SalmOS is open").into(),
            count => tr_with("{count} tasks. They run while SalmOS is open", &[("count", &count)]),
        }
    }

    fn time(&self, at_ms: Option<u64>) -> &str {
        at_ms.and_then(|at_ms| self.times.get(&at_ms)).map_or("", String::as_str)
    }
}

/// The start of the request, because a task has no other name.
fn name(plan: &Plan) -> String {
    shorten(plan.prompt.lines().next().unwrap_or_default(), MAX_TASK)
}

fn welcome() -> Vec<UiNode> {
    let example = tr("For example every morning: “Read my notes and write what is due today into \
                   today.txt”.");
    vec![
        text(tr("The agent can work for you later"), TextStyle::Heading),
        text(example, TextStyle::Normal),
        dim(tr("Press the plus to write the first task.")),
    ]
}
