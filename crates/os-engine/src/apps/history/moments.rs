//! The steps in the history as places to go to. The taskbar uses them too, for its two arrows.

use os_core::{Actor, SystemInfo};

use crate::apps::widgets::shorten;
use crate::history::TOOK_BACK;

const YOU: &str = "You";

/// How the person at this computer calls whoever did something.
pub fn who(actor: &Actor) -> String {
    match actor {
        Actor::Human => YOU.into(),
        Actor::Agent(_) => "Agent".into(),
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
            return "Before the first step that SalmOS remembers".into();
        };
        let who = match actor {
            Actor::Agent(_) => "The agent".into(),
            _ => who(actor),
        };
        let why = self.why.as_ref().map_or(String::new(), |why| format!(", {why}"));
        format!("{who} did this {}{why}", ago(now_ms.saturating_sub(at_ms)))
    }
}

fn ago(ms: u64) -> String {
    let minutes = ms / 60_000;
    let (number, unit) = match minutes {
        0 => return "just now".into(),
        1..60 => (minutes, "minute"),
        60..1440 => (minutes / 60, "hour"),
        _ => (minutes / 1440, "day"),
    };
    format!("{number} {unit}{} ago", if number == 1 { "" } else { "s" })
}

/// The start and the end of every step, oldest first. One step can be several changes: `save`
/// changes the app and writes a file. Undo takes them back together, so they are one moment.
pub fn moments(system: &SystemInfo) -> Vec<Moment> {
    let label = "The beginning".into();
    let mut moments = vec![Moment { at_ms: None, actor: None, position: 0, label, why: None }];
    let mut position = 0;
    for step in system.changes.chunk_by(|a, b| a.seq == b.seq) {
        position += step.len();
        let mut label = step[0].label.clone();
        for also in &step[1..] {
            // Once is enough for a step that takes back several changes.
            let mut letters = also.label.strip_prefix(TOOK_BACK).unwrap_or(&also.label).chars();
            let first = letters.next().map(|letter| letter.to_ascii_lowercase());
            label.extend([", "]);
            label.extend(first.into_iter().chain(letters));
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
