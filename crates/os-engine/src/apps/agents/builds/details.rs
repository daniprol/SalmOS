//! The facts about one build on its page: what it may do, how far the agent is, its checks and its files.

use os_core::ui::{Stage, StepItem};
use os_core::{Build, Capability, IconName, Run, UiNode, to_translate, tr, tr_with};

use super::view::part;
use crate::apps::agents::plan;
use crate::apps::app_words::abilities;
use crate::apps::widgets::{count, dim, steps, table};

const NO_ABILITIES: &str = to_translate("It can't touch files, run commands or ask the agent.");

pub fn count_lines(number: usize) -> String {
    count(number, tr("1 line"), tr("{count} lines"))
}

/// Without a good check, an empty list says nothing about what the app may do.
pub(super) fn is_known(build: &Build) -> bool {
    let is_fine = build.checks.as_ref().is_some_and(|checks| checks.problems.is_empty());
    is_fine || !build.may().is_nothing()
}

pub(super) fn may_do(build: &Build) -> String {
    let may = build.may();
    if may.is_nothing() {
        return tr(NO_ABILITIES).into();
    }
    let can = tr_with("It can {abilities}.", &[("abilities", &abilities(&may))]);
    if may.folders.is_empty() {
        return can;
    }
    let folders = may.folders.join(", ");
    format!("{can} {}", tr_with("It uses only the files in {folders}.", &[("folders", &folders)]))
}

/// The plan of the agent, and what it does now.
pub(super) fn progress(run: &Run) -> UiNode {
    let plan = plan(run);
    let mut lines = Vec::new();
    if !plan.is_empty() {
        lines.push(steps("plan", plan, None));
    }
    lines.push(dim(run.now().map_or(tr("Thinking"), |step| &step.label)));
    part(tr("How far it is"), lines)
}

pub(super) fn checks(build: &Build) -> Vec<UiNode> {
    let line = |stage, label: String| StepItem { stage, label, ..StepItem::default() };
    let Some(checks) = &build.checks else {
        let label = tr("Not checked since the last change").into();
        return vec![steps("checks", vec![line(Stage::Waiting, label)], None)];
    };
    let passed = match checks.passed {
        0 => line(Stage::Failed, tr("No test passed").into()),
        passed => line(Stage::Done, count(passed, tr("1 test passed"), tr("{count} tests passed"))),
    };
    let mut lines = Vec::new();
    if build.from_run.is_some() && checks.problems.is_empty() {
        if !checks.same_as_task.is_empty() {
            let files = checks.same_as_task.join(", ");
            let same = tr_with("Writes the same as the task: {files}", &[("files", &files)]);
            lines.push(line(Stage::Done, same));
        }
        let asks = build.capabilities.contains(&Capability::AskAgent);
        let who =
            if asks { tr("Asks the agent when you use it") } else { tr("Runs without the agent") };
        lines.push(line(Stage::Done, who.into()));
    }
    lines.push(passed);
    let problems = checks.problems.iter().map(|problem| line(Stage::Failed, problem.clone()));
    lines.extend(problems);
    vec![steps("checks", lines, None)]
}

pub(super) fn parts(build: &Build) -> UiNode {
    let size = |lines| match lines {
        0 => tr("not written yet").into(),
        lines => count_lines(lines),
    };
    let rows = build.parts.iter().map(|part| vec![part.name.clone(), size(part.lines)]);
    let icons = build.parts.iter().map(|_| IconName::File).collect();
    table("part", &[tr("File"), tr("Size")], rows.collect(), icons, None)
}
