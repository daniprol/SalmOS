//! How Scheduled looks: the tasks in a table at the left, and the selected one or a new one at the right.

use os_core::{ButtonKind, IconName, Outcome, Plan, ScheduledTask, TextStyle, UiNode, tr, tr_with};

use super::Scheduled;
use super::draft::{self, Draft};
use crate::apps::widgets::{checkbox, dim, note, page, row, scroll, shorten, split, table, text};

const MAX_TASK: usize = 30;

impl Scheduled {
    pub(super) fn default_view(&self) -> UiNode {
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
        let switch = checkbox("switch", tr("On"), task.on);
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
