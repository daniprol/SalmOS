//! The steps in the history as places to go to. The taskbar uses them too, for its two arrows.

use os_core::run::go_on_with;
use os_core::{Actor, SystemInfo, to_translate, tr, tr_with};

use crate::apps::widgets::shorten;
use crate::history::TOOK_BACK;

const YOU: &str = to_translate("You");

/// How the person at this computer calls whoever did something.
pub fn who(actor: &Actor) -> String {
    match actor {
        Actor::Human => tr(YOU).into(),
        Actor::Agent(_) => tr("Agent").into(),
        Actor::Device(name) => tr_with("You at {computer}", &[("computer", name)]),
        Actor::Remote(name) => name.clone(),
        Actor::System => "SalmOS".into(),
    }
}

/// A place in the history to travel to.
#[derive(Debug, PartialEq)]
pub struct Moment {
    /// When the step ended, and who did it. The beginning has neither.
    pub at_ms: Option<u64>,
    pub actor: Option<Actor>,
    /// How many changes are in effect at this moment.
    pub position: usize,
    /// The step that led here.
    pub label: String,
    /// What the agent did it for.
    pub why: Option<String>,
}

impl Moment {
    /// The label, and who did it when it was somebody else.
    pub fn for_tip(&self, max: usize) -> String {
        let label = shorten(&self.label, max);
        match &self.actor {
            None | Some(Actor::Human) => label,
            Some(actor) => format!("{label} ({})", who(actor)),
        }
    }

    pub fn is_by_agent(&self) -> bool {
        matches!(self.actor, Some(Actor::Agent(_)))
    }

    /// Who did it, when and what for, in a sentence.
    pub fn story(&self, now_ms: u64) -> String {
        let (Some(actor), Some(at_ms)) = (&self.actor, self.at_ms) else {
            return tr("Before the first step that SalmOS remembers").into();
        };
        let when = ago(now_ms.saturating_sub(at_ms));
        let story = match actor {
            Actor::Human => tr_with("You did this {when}", &[("when", &when)]),
            Actor::Agent(_) => tr_with("The agent did this {when}", &[("when", &when)]),
            _ => tr_with("{who} did this {when}", &[("who", &who(actor)), ("when", &when)]),
        };
        self.why.as_ref().map_or(story.clone(), |why| format!("{story}, {why}"))
    }
}

pub fn ago(ms: u64) -> String {
    let minutes = ms / 60_000;
    let (count, text) = match minutes {
        0 => return tr("just now").into(),
        1 => return tr("1 minute ago").into(),
        2..60 => (minutes, to_translate("{count} minutes ago")),
        60..120 => return tr("1 hour ago").into(),
        120..1440 => (minutes / 60, to_translate("{count} hours ago")),
        1440..2880 => return tr("1 day ago").into(),
        _ => (minutes / 1440, to_translate("{count} days ago")),
    };
    tr_with(text, &[("count", &count)])
}

/// The start and the end of every step, oldest first. One step can be several changes: `save`
/// changes the app and writes a file. Undo takes them back together, so they are one moment.
pub fn moments(system: &SystemInfo) -> Vec<Moment> {
    let label = tr("The beginning").into();
    let mut moments = vec![Moment { at_ms: None, actor: None, position: 0, label, why: None }];
    let mut position = 0;
    for step in system.changes.chunk_by(|a, b| a.seq == b.seq) {
        position += step.len();
        let mut label = step[0].label.clone();
        for also in &step[1..] {
            // Once is enough for a step that takes back several changes.
            let also = also.label.strip_prefix(tr(TOOK_BACK)).unwrap_or(&also.label);
            label += &format!(", {}", go_on_with(also));
        }
        let at_ms = step.iter().map(|change| change.at_ms).max();
        let (actor, why) = (Some(step[0].actor.clone()), step[0].why.clone());
        moments.push(Moment { at_ms, actor, position, label, why });
    }
    moments
}

/// The index of the moment that the desktop is in.
pub fn current(moments: &[Moment], system: &SystemInfo) -> usize {
    moments.iter().rposition(|moment| moment.position <= system.position).unwrap_or(0)
}
