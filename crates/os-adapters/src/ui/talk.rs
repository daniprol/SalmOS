//! The conversation in the agent box: what the person asked, what the agent did, and what it said.

use os_core::{Outcome, Run, StepKind, StepState, tr};

#[derive(Debug, Clone, PartialEq)]
pub enum Said {
    ByPerson(String),
    /// Something that the agent did, such as `Changed Notes`.
    Did(String),
    ByAgent(String),
    /// Why the agent could not do it.
    Problem(String),
}

/// Oldest first. What the agent does just now is not in it: the box has a line of its own for that.
pub fn talk<'d>(runs: impl Iterator<Item = &'d Run>) -> Vec<Said> {
    let mut said = Vec::new();
    for run in runs {
        said.push(Said::ByPerson(run.request.clone()));
        let did = steps(run);
        let did_nothing = did.is_empty();
        said.extend(did.into_iter().map(|step| Said::Did(step.into())));
        let reply = run.reply.trim_end();
        if !reply.is_empty() {
            said.push(Said::ByAgent(reply.into()));
        }
        match &run.outcome {
            Outcome::Failed(problem) => said.push(Said::Problem(problem.clone())),
            Outcome::Stopped => said.push(Said::Did(tr("Stopped").into())),
            Outcome::Done if did_nothing && reply.is_empty() => {
                said.push(Said::Did(tr("Done").into()));
            }
            Outcome::Done | Outcome::Waiting | Outcome::Working => {}
        }
    }
    said
}

/// Also what the agent looked at. What failed is not here, because it tried again.
fn steps(run: &Run) -> Vec<&str> {
    let is_shown = |kind| !matches!(kind, StepKind::Think | StepKind::Plan | StepKind::Say);
    let steps = run.steps.iter().filter(|it| it.state == StepState::Done && is_shown(it.kind));
    let mut steps: Vec<&str> = steps.map(|step| step.label.as_str()).collect();
    steps.dedup();
    steps
}
