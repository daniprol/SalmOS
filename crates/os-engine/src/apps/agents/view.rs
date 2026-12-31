//! The window of Agents: the runs at the left, and at the right the plan and the steps of one.

use os_core::ui::{Stage, StepItem};
use os_core::{
    ButtonKind, IconName, Outcome, Run, RunStep, StepState, TextStyle, UiNode, Used, to_translate,
    tr, tr_with,
};

use super::{Agents, Page};
use crate::apps::usage::{money, short};
use crate::apps::widgets::{
    button, column, dim, input, note, page, row, section, shorten, split, steps, text,
};
use crate::builds::build_of;

const MAX_TITLE: usize = 70;
const APP_FROM_TASK: &str = to_translate(
    "An agent builds it from the steps and copies of the files. Private files stay out.",
);

impl Agents {
    pub(super) fn default_view(&self) -> UiNode {
        if self.works.is_part() {
            return page(tr("Work"), 460, 520, vec![self.works.view_part()]);
        }
        let (tools, content) = match self.page {
            Page::Runs => (self.tools(), self.content()),
            Page::Builds => (self.builds.tools(), self.builds.content(&self.runs)),
            Page::Copies => (self.copies.tools(), self.copies.content(&self.runs)),
            Page::Works => (Vec::new(), self.works.content()),
        };
        let toolbar = row([self.page_buttons(), tools].concat());
        page(tr("Agents"), 880, 520, [vec![toolbar], content].concat())
    }

    /// The pages of the window.
    fn page_buttons(&self) -> Vec<UiNode> {
        let button = |id, label: &str, page| {
            let mut button = UiNode::button(id, label, ButtonKind::Normal);
            if let UiNode::Button { active, .. } = &mut button {
                *active = page == self.page;
            }
            button
        };
        let builds = match self.builds.ready() {
            0 => tr("Builds").into(),
            ready => tr_with("Builds: {ready} ready", &[("ready", &ready)]),
        };
        let copies = match self.copies.waiting() {
            0 => tr("Copies").into(),
            1 => tr("Copies: 1 waits").into(),
            waiting => tr_with("Copies: {waiting} wait", &[("waiting", &waiting)]),
        };
        let works = match self.works.needy() {
            0 => tr("Work").into(),
            count => tr_with("Work: {count} for you", &[("count", &count)]),
        };
        vec![
            button("runs", tr("Runs"), Page::Runs),
            button("works", &works, Page::Works),
            button("builds", &builds, Page::Builds),
            button("copies", &copies, Page::Copies),
        ]
    }

    fn content(&self) -> Vec<UiNode> {
        let content = match self.shown() {
            Some(run) => split(0.32, self.runs(run), self.about(run)),
            None => column(vec![
                text(tr("Nothing yet"), TextStyle::Heading),
                dim(if self.has_agent {
                    tr("Ask the agent for something. You can watch every step of it here.")
                } else {
                    tr("No agent is connected. Choose one in Settings.")
                }),
            ]),
        };
        vec![content, dim(tr("The latest requests and their helpers. Usage has what they cost"))]
    }

    fn tools(&self) -> Vec<UiNode> {
        let shown = self.shown();
        let is_open = shown.is_some_and(|run| run.outcome.is_open());
        let (icon, tip) = if self.is_paused() {
            (IconName::Play, tr("Go on"))
        } else {
            (IconName::Pause, tr("Pause"))
        };
        let tool = |id, icon, tip, enabled| UiNode::icon_button(id, icon, tip, enabled);
        vec![
            tool("pause", icon, tip, is_open),
            tool("stop", IconName::Stop, tr("Stop it, with its helpers"), is_open),
            tool(
                "undo",
                IconName::Undo,
                tr("Undo everything that it changed"),
                shown.is_some_and(|run| run.can_undo),
            ),
            tool(
                "changes",
                IconName::Clock,
                tr("Show what it changed"),
                shown.is_some_and(|run| run.changed.is_some()),
            ),
            note(self.status()),
        ]
    }

    fn status(&self) -> String {
        if let Some(reason) = &self.work.paused {
            return reason.clone();
        }
        let count = |wanted| self.runs.iter().filter(|run| stage(run) == wanted).count();
        let (working, asking) = (count(Stage::Working), count(Stage::Asking));
        let working = match working {
            0 => String::new(),
            1 => tr("1 agent works").into(),
            count => tr_with("{count} agents work", &[("count", &count)]),
        };
        let asking = match asking {
            0 => String::new(),
            1 => tr("1 asks you something").into(),
            count => tr_with("{count} ask you something", &[("count", &count)]),
        };
        match (working.is_empty(), asking.is_empty()) {
            (true, true) => tr("No agent is working").into(),
            (false, false) => {
                format!("{working}, {asking}")
            }
            _ => working + &asking,
        }
    }

    fn runs(&self, shown: &Run) -> UiNode {
        let lines = self.lines();
        let item = |(run, depth): &(&Run, u8)| StepItem {
            stage: stage(run),
            label: title(run),
            detail: self.time_of(run).unwrap_or_default(),
            depth: *depth,
        };
        UiNode::Steps {
            id: "run".into(),
            items: lines.iter().map(item).collect(),
            selected_index: lines.iter().position(|(run, _)| run.id == shown.id),
            follow: false,
        }
    }

    fn about(&self, run: &Run) -> UiNode {
        let mut parts = Vec::new();
        if run.request.trim() != title(run) {
            parts.push(text(run.request.trim(), TextStyle::Normal));
        }
        if !run.plan.is_empty() {
            let steps = steps("plan", plan(run), None);
            parts.push(section(tr("Plan"), vec![steps]));
        }
        let mut items: Vec<_> = run.steps.iter().map(|step| self.step_item(run, step)).collect();
        if run.outcome == Outcome::Working && run.now().is_none() {
            let stage = if self.is_paused() { Stage::Paused } else { Stage::Working };
            items.push(StepItem { stage, label: tr("Thinking").into(), ..StepItem::default() });
        }
        let picked = self.step.and_then(|index| Some((index, run.steps.get(index)?)));
        if !items.is_empty() {
            let steps = steps("step", items, picked.map(|(index, _)| index));
            parts.push(section(tr("Steps"), vec![steps]));
        }
        if let Some((_, step)) = picked {
            parts.push(details(step));
        }
        if !run.reply.trim().is_empty() {
            let answer = text(run.reply.trim(), TextStyle::Normal);
            parts.push(section(tr("Answer"), vec![answer]));
        }
        if let Outcome::Failed(problem) = &run.outcome {
            parts.push(text(problem, TextStyle::Error));
        }
        if !run.foreign.is_empty() {
            let sources: Vec<String> = run.foreign.iter().map(ToString::to_string).collect();
            parts.push(dim(tr_with(
                "Not from you, but it has read: {sources}",
                &[("sources", &sources.join(", "))],
            )));
        }
        let mut page = vec![text(title(run), TextStyle::Heading), dim(self.facts(run))];
        page.extend(self.app_from(run));
        page.push(UiNode::Scroll {
            // Each run starts where it is interesting: at the end while it goes on.
            id: format!("page:{}", run.id),
            follow: run.outcome.is_open() && picked.is_none(),
            children: parts,
        });
        column(page)
    }

    /// The button that makes an app from a run, and below it the question what should be different.
    fn app_from(&self, run: &Run) -> Vec<UiNode> {
        if run.outcome != Outcome::Done
            || run.parent.is_some()
            || build_of(&run.conversation).is_some()
        {
            return Vec::new();
        }
        if run.build.is_some() {
            return vec![row(vec![button("see_app", tr("See the app"), true)])];
        }
        let Some(making) = self.making(&run.id) else {
            let mut make = button("make_app", tr("Make an app"), self.can_make(run));
            if let UiNode::Button { tip, .. } = &mut make
                && !run.can_be_app()
            {
                *tip = tr("An app couldn't do this again").into();
            }
            return vec![row(vec![make])];
        };
        vec![
            input(
                "wish",
                &making.wish,
                tr("What should be different each time? Such as the month"),
            ),
            dim(tr(APP_FROM_TASK)),
            row(vec![
                UiNode::button("make", tr("Make"), ButtonKind::Primary),
                button("make_app", tr("Not now"), true),
            ]),
        ]
    }

    /// Such as `On a copy · Notes · 4:10 · 48 k tokens · $0.31 · 3 helpers`, with what the helpers used.
    fn facts(&self, run: &Run) -> String {
        let helpers = self.helpers(&run.id);
        let used = helpers.iter().fold(run.used.clone(), |sum, helper| add(sum, &helper.used));
        let mut facts: Vec<String> = self.copies.about(run).into_iter().collect();
        facts.extend((!run.program.is_empty()).then(|| run.program.clone()));
        facts.push(match run.window_title.as_str() {
            "" => tr("Whole desktop").into(),
            title => title.into(),
        });
        facts.extend(run.mode.map(|mode| tr(mode.name()).to_string()));
        facts.extend(self.time_of(run));
        let tokens = used.input_tokens + used.output_tokens;
        if tokens > 0 {
            facts.extend([tr_with("{count} tokens", &[("count", &short(tokens))]), money(&used)]);
        }
        match helpers.len() {
            0 => {}
            1 => facts.push(tr("1 helper").into()),
            count => facts.push(tr_with("{count} helpers", &[("count", &count)])),
        }
        facts.join(" · ")
    }

    /// How long it took, or takes so far. `None` while it waits for its turn, and for a moment.
    fn time_of(&self, run: &Run) -> Option<String> {
        let end = run.ended_ms.unwrap_or(self.work.now_ms);
        Some(end.saturating_sub(run.started_ms?)).filter(|ms| *ms >= 1000).map(time)
    }

    fn step_item(&self, run: &Run, step: &RunStep) -> StepItem {
        let stage = match step.state {
            StepState::Done => Stage::Done,
            StepState::Failed => Stage::Failed,
            _ if !run.outcome.is_open() => Stage::Stopped,
            StepState::Asking => Stage::Asking,
            StepState::Running if self.is_paused() => Stage::Paused,
            StepState::Running => Stage::Working,
        };
        let is_now = matches!(stage, Stage::Asking | Stage::Working);
        let so_far = is_now.then(|| self.work.now_ms.saturating_sub(step.at_ms));
        // A step of a moment has no time worth reading.
        let took_ms = step.took_ms.or(so_far).filter(|ms| *ms >= 1000);
        let detail = took_ms.map(time).unwrap_or_default();
        StepItem { stage, label: step.label.clone(), detail, depth: 0 }
    }
}

/// The first one that is not done is what it works on.
pub fn plan(run: &Run) -> Vec<StepItem> {
    let next = run.plan.iter().position(|item| !item.done);
    let item = |(index, item): (usize, &os_core::PlanItem)| {
        let stage = match item.done {
            true => Stage::Done,
            false if Some(index) == next && run.outcome.is_open() => stage(run),
            false => Stage::Waiting,
        };
        StepItem { stage, label: item.text.clone(), ..StepItem::default() }
    };
    run.plan.iter().enumerate().map(item).collect()
}

/// What exactly the agent wanted, and what came of it.
fn details(step: &RunStep) -> UiNode {
    let parts = [&step.input, &step.output].into_iter().filter(|part| !part.trim().is_empty());
    let mut parts: Vec<_> = parts.map(|part| text(part.trim_end(), TextStyle::Mono)).collect();
    if parts.is_empty() {
        parts.push(dim(tr("There is nothing more to see of this step.")));
    }
    section(&step.label, parts)
}

fn stage(run: &Run) -> Stage {
    let asks = run.now().is_some_and(|step| step.state == StepState::Asking);
    match run.outcome {
        Outcome::Waiting | Outcome::Working if run.paused => Stage::Paused,
        Outcome::Waiting => Stage::Waiting,
        Outcome::Working if asks => Stage::Asking,
        Outcome::Working => Stage::Working,
        Outcome::Done => Stage::Done,
        Outcome::Stopped => Stage::Stopped,
        Outcome::Failed(_) => Stage::Failed,
    }
}

/// The name of a helper, or the first line of a request.
fn title(run: &Run) -> String {
    let line = run.request.trim().lines().next().unwrap_or_default();
    if run.name.is_empty() { shorten(line, MAX_TITLE) } else { run.name.clone() }
}

fn add(sum: Used, more: &Used) -> Used {
    Used {
        calls: sum.calls + more.calls,
        cost_usd: sum.cost_usd + more.cost_usd,
        unpriced: sum.unpriced + more.unpriced,
        input_tokens: sum.input_tokens + more.input_tokens,
        cached_tokens: sum.cached_tokens + more.cached_tokens,
        output_tokens: sum.output_tokens + more.output_tokens,
        latency_ms: sum.latency_ms,
    }
}

/// Such as `12 s`, `1:40` or `2:05:00`.
fn time(ms: u64) -> String {
    let seconds = ms / 1000;
    match (seconds / 3600, seconds / 60 % 60, seconds % 60) {
        (0, 0, seconds) => format!("{seconds} s"),
        (0, minutes, seconds) => format!("{minutes}:{seconds:02}"),
        (hours, minutes, seconds) => format!("{hours}:{minutes:02}:{seconds:02}"),
    }
}
