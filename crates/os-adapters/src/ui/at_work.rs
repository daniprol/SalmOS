//! What the agents do now. Several can work at once: the one of the conversation in the agent box
//! comes first there, and every window that an agent works on has a sign.

use os_core::ui::Stage;
use os_core::{Desktop, Outcome, Run, StepKind, tr, tr_with};

use super::agent_box::trial_of;
use super::card::is_waiting;
use super::view_state::DESKTOP;

/// The request in the line above the input: one of the conversation `about` if there is any.
/// Those that ask something have a card.
pub fn working<'d>(desktop: &'d Desktop, about: &str) -> Option<&'d Run> {
    let of_this_one = at_work(desktop).find(|run| run.conversation == about);
    of_this_one.or_else(|| at_work(desktop).next())
}

fn at_work(desktop: &Desktop) -> impl Iterator<Item = &Run> {
    desktop.agent.runs.iter().filter(|run| {
        let is_working = run.outcome == Outcome::Working && !run.paused;
        is_working && run.parent.is_none() && !is_waiting(run, desktop)
    })
}

/// The windows that agents work on, also while they wait for an answer of the person.
pub fn worked_on(desktop: &Desktop) -> Vec<&str> {
    let runs = desktop.agent.runs.iter().filter(|_| desktop.agent.paused.is_none());
    let runs = runs.filter(|run| run.outcome == Outcome::Working && !run.paused);
    runs.map(|run| trial_of(run, desktop).unwrap_or(&run.window_id)).collect()
}

/// What the agent does now, and how much waits. `None` when it has nothing to do.
pub fn work_line(desktop: &Desktop, about: &str) -> Option<(Stage, String)> {
    let agent = &desktop.agent;
    let (stage, mut line) = match (&agent.paused, working(desktop, about)) {
        (Some(reason), _) => (Stage::Paused, reason.clone()),
        (None, Some(working)) => {
            let place = place_of(working, desktop);
            let line = match working.steps.as_slice() {
                [] if working.conversation == DESKTOP => tr("Working").into(),
                [] => tr_with("Working on {place}", &[("place", &place)]),
                [.., step] => {
                    let line = match working.steps.as_slice() {
                        // While it thinks, what it did before says more.
                        [.., before, _] if step.kind == StepKind::Think => {
                            tr_with("{step}, thinking", &[("step", &before.label)])
                        }
                        _ => step.label.clone(),
                    };
                    if working.conversation == about { line } else { format!("{place}: {line}") }
                }
            };
            let line = match working.branch {
                Some(_) => tr_with("On a copy: {step}", &[("step", &line)]),
                None => line,
            };
            (Stage::Working, line)
        }
        (None, None) => return None,
    };
    let others = at_work(desktop).count().saturating_sub(1);
    if stage == Stage::Working && others > 0 {
        line += &tr_with(", {others} more at work", &[("others", &others)]);
    }
    let is_waiting = |it: &&Run| match agent.paused {
        Some(_) => it.outcome.is_open(),
        None => it.outcome == Outcome::Waiting,
    };
    let waiting = agent.runs.iter().filter(is_waiting).count();
    if waiting > 0 {
        line += &tr_with(", {waiting} waiting", &[("waiting", &waiting)]);
    }
    Some((stage, line))
}

/// What a request is about, such as the title of the window.
pub fn place_of(run: &Run, desktop: &Desktop) -> String {
    let known = desktop.agent.conversations.iter().find(|it| it.id == run.conversation);
    let title = known.map_or(&run.window_title, |it| &it.title);
    if title.is_empty() { tr("Whole desktop").into() } else { title.clone() }
}
