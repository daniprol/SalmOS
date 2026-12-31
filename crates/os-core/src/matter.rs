//! Work of the agent that takes days or weeks, because others have to answer or a day has to come: a claim, an order,
//! an application.
//!
//! The agent works on it in rounds. Each one ends with what it waits for, and SalmOS wakes it when that happens. No model
//! watches: a [`Wait`] is compared by plain code, so waiting costs nothing. People read *work*, the code says *matter*.
//!
//! A [`Matter`] has everything that the next round needs, and nothing in it is about this computer or its windows but
//! [`Matter::window`]. So it can go on at another computer of the person one day.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::calendar::Date;
use crate::error::OsError;
use crate::foreign::Source;
use crate::history::SavedWindow;
use crate::language::{tr, tr_with};
use crate::run::PlanItem;

/// The conversation of a work is this and its number.
pub const MATTER: &str = "matter:";
/// How many things one work can wait for.
const MAX_WAITS: usize = 6;
/// The agent reads its note in each round, and nobody else shortens it.
const MAX_NOTE: usize = 6_000;
const MAX_NEEDS: usize = 600;
const MAX_STEPS: usize = 30;

/// For each event that an app tells others about, the names of its fields with a few words about each, see
/// [`crate::App::tells`].
pub type Tells = crate::app::MessageFields;

/// A work with everything that is known about it.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Matter {
    pub id: u64,
    /// A few words of the agent, such as `Water damage claim`.
    pub title: String,
    /// The words of the person who gave it to the agent.
    pub goal: String,
    pub began_ms: u64,
    pub state: MatterState,
    /// What is done and what is still to come, in the words of the agent.
    pub steps: Vec<PlanItem>,
    /// What happened, oldest first. SalmOS writes this, never the agent.
    pub events: Vec<MatterEvent>,
    /// What the agent wrote down for its next round. It remembers nothing else.
    pub note: String,
    /// What the person has to do or decide now. Empty when that is nothing.
    pub needs: String,
    /// The first of these that happens wakes the agent.
    pub waits: Vec<Wait>,
    /// What the person said yes to. For another sender or another file the agent asks again.
    pub agreed: Vec<Wait>,
    /// What happened that no round has worked on yet.
    pub woken_by: Vec<Wait>,
    /// How many of those the agent knows about by now.
    #[serde(skip)]
    pub given: usize,
    /// How each file and folder in `waits` looked when the agent began to wait.
    pub files: BTreeMap<String, String>,
    /// What the agent told the person last.
    pub said: String,
    /// The [`crate::Run`] that ended last with what the agent waits for.
    pub waits_since: String,
    /// How many rounds there were since the person had a hand in it.
    pub rounds: usize,
    /// The window that shows it. Empty until there is one.
    pub window: String,
    /// That window as it was after the last round, to open it again.
    pub saved: Option<SavedWindow>,
    /// What the agent has read for it that is not from the person.
    pub foreign: Vec<Source>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MatterState {
    /// The agent works on it now.
    #[default]
    Working,
    Waiting,
    /// Nothing wakes the agent until the person lets it go on.
    Paused,
    /// It is done, or the person ended it.
    Over,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MatterEvent {
    pub at_ms: u64,
    pub what: Happened,
}

/// Something that SalmOS saw itself, so that the person can rely on it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum Happened {
    /// The person gave the work to the agent, and said yes to what it waits for.
    Began,
    /// This woke the agent.
    Woke {
        wait: Wait,
    },
    /// The agent did something, in the words of its steps, such as `Wrote a.md`.
    Did {
        what: String,
    },
    /// The agent asked the person for something.
    Asked {
        what: String,
    },
    /// The person answered. Their words are not repeated.
    Answered,
    Paused,
    WentOn,
    Failed {
        problem: String,
    },
    Ended,
}

/// What the agent waits for.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "what", rename_all = "snake_case")]
pub enum Wait {
    /// A moment where the person is, such as `2027-01-14 09:00`. The time can be missing.
    Day { at: String },
    /// An app tells that something happened, see [`crate::App::tells`]. All fields in `fields` have to be the same.
    Told {
        app: String,
        event: String,
        #[serde(default, rename = "where")]
        fields: Map<String, Value>,
    },
    /// A file is new or different, or anything in a folder.
    File { path: String },
}

impl Wait {
    /// `2027-01-14 09:00`, also when only the day was said. Such texts are in the order of time.
    pub fn moment(&self) -> Option<String> {
        const MORNING: &str = "09:00";
        let Wait::Day { at } = self else { return None };
        let (day, time) = at.trim().split_once([' ', 'T']).unwrap_or((at.trim(), MORNING));
        let time = time.get(..5)?;
        let (hour, minute) = time.split_once(':')?;
        let is_time = hour.parse::<u32>().ok()? < 24 && minute.parse::<u32>().ok()? < 60;
        // `Date` also reads short forms, which would not be in the order of time.
        let is_day = day.len() == 10 && Date::read(day).is_some();
        (is_time && is_day).then(|| format!("{day} {time}"))
    }

    /// Whether this is what an app just told.
    pub fn is_told(&self, by: &str, told: &str, fields: &BTreeMap<String, Value>) -> bool {
        let Wait::Told { app, event, fields: wanted } = self else { return false };
        app == by
            && event == told
            && wanted
                .iter()
                .all(|(name, value)| fields.get(name).is_some_and(|it| is_same(it, value)))
    }

    /// For people, to go after `It goes on when` or `Go on by itself when`. `title` is how people know the app.
    pub fn in_words(&self, title: &str) -> String {
        match self {
            Wait::Day { at } => {
                let at = self.moment().unwrap_or_else(|| at.clone());
                tr_with("it is {time}", &[("time", &at)])
            }
            Wait::File { path } => tr_with("something changes in {path}", &[("path", path)]),
            Wait::Told { app, event, fields } => {
                let value = |it: &Value| it.as_str().map_or_else(|| it.to_string(), String::from);
                let from = fields.get("from").map(value);
                if let ("mail", "letter", Some(from)) = (app.as_str(), event.as_str(), from) {
                    return tr_with("a letter from {sender} comes", &[("sender", &from)]);
                }
                // The names are for code. The values are what the person wrote there.
                let fields: Vec<String> = fields.values().map(value).collect();
                let event = event.replace(['_', '-'], " ");
                let told = if fields.is_empty() {
                    event
                } else {
                    format!("{event} ({})", fields.join(", "))
                };
                tr_with("{app} says: {event}", &[("app", &title), ("event", &told)])
            }
        }
    }
}

/// Models write numbers as texts and addresses in capital letters.
fn is_same(one: &Value, other: &Value) -> bool {
    let words = |it: &Value| it.as_str().map_or_else(|| it.to_string(), String::from);
    words(one).trim().to_lowercase() == words(other).trim().to_lowercase()
}

/// How the agent ends a round.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Round {
    pub waits: Vec<Wait>,
    /// See [`Matter::title`].
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub title: String,
    #[serde(default)]
    pub steps: Vec<PlanItem>,
    #[serde(default)]
    pub note: String,
    #[serde(default)]
    pub needs: String,
    /// The window that the agent made for this work.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub window_id: String,
}

impl Round {
    /// Whether it makes sense at this moment, such as `2026-12-31 14:00`. The answer is for the agent.
    pub fn check(&self, now: &str) -> Result<(), OsError> {
        let too_long = |text: &str, max| text.chars().count() > max;
        let problem = if self.waits.is_empty() {
            "`waits` is empty. When there is nothing to wait for, end with `reply`".into()
        } else if self.waits.len() > MAX_WAITS || self.steps.len() > MAX_STEPS {
            format!("at most {MAX_WAITS} `waits` and {MAX_STEPS} `steps`")
        } else if self.note.trim().is_empty() {
            "write into `note` what you have to know when you wake up".into()
        } else if too_long(&self.note, MAX_NOTE) || too_long(&self.needs, MAX_NEEDS) {
            format!("`note` has at most {MAX_NOTE} letters, and `needs` {MAX_NEEDS}")
        } else {
            return self.waits.iter().try_for_each(|wait| check_wait(wait, now));
        };
        Err(OsError::Invalid(problem))
    }
}

fn check_wait(wait: &Wait, now: &str) -> Result<(), OsError> {
    let problem = match wait {
        Wait::Day { at } => match wait.moment() {
            None => format!("write `at` as `2027-01-14 09:00`, not as `{at}`"),
            Some(moment) if moment.as_str() <= now => format!("`{at}` is over already"),
            Some(_) => return Ok(()),
        },
        Wait::Told { fields, .. } if fields.is_empty() => {
            "`where` needs at least one field, or everything would wake you".into()
        }
        Wait::File { path } if path.trim().is_empty() => "`path` is empty".into(),
        _ => return Ok(()),
    };
    Err(OsError::Invalid(problem))
}

impl Matter {
    /// Whether the person has to do something now.
    pub fn needs_person(&self) -> bool {
        !self.needs.is_empty() && matches!(self.state, MatterState::Waiting | MatterState::Paused)
    }

    /// For one line in a list.
    /// For a list of what the agent does by itself, and for the agent.
    pub fn in_brief(&self) -> Value {
        json!({
            "id": self.id,
            "title": self.title,
            "state": self.state_in_words(),
            "needs": self.needs,
            "window": self.window,
        })
    }

    pub fn state_in_words(&self) -> &'static str {
        match self.state {
            MatterState::Working => tr("The agent works on it"),
            _ if self.needs_person() => tr("Needs you"),
            MatterState::Waiting => tr("Waits"),
            MatterState::Paused => tr("Paused"),
            MatterState::Over => tr("Over"),
        }
    }

    /// What the person has not said yes to yet. A day is only about the clock.
    pub fn new_waits(&self, waits: &[Wait]) -> Vec<Wait> {
        let is_new = |wait: &&Wait| !matches!(wait, Wait::Day { .. }) && !self.covers(wait);
        waits.iter().filter(is_new).cloned().collect()
    }

    /// Whether the person agreed to this one, or to one that is wider: the same event with fewer fields.
    fn covers(&self, wait: &Wait) -> bool {
        self.agreed.iter().any(|agreed| match (agreed, wait) {
            (
                Wait::Told { app, event, fields },
                Wait::Told { app: other, event: other_event, fields: wanted },
            ) => {
                let is_wanted = |(name, value): (&String, &Value)| {
                    wanted.get(name).is_some_and(|it| is_same(it, value))
                };
                app == other && event == other_event && fields.iter().all(is_wanted)
            }
            _ => agreed == wait,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wait(value: Value) -> Wait {
        serde_json::from_value(value).unwrap()
    }

    fn letter(from: &str) -> Wait {
        wait(json!({ "what": "told", "app": "mail", "event": "letter", "where": { "from": from } }))
    }

    #[test]
    fn a_moment_can_be_a_day_and_is_in_the_order_of_time() {
        let moment = |at: &str| Wait::Day { at: at.into() }.moment();
        assert_eq!(moment("2027-01-14").as_deref(), Some("2027-01-14 09:00"));
        assert_eq!(moment("2027-01-14T18:30:00").as_deref(), Some("2027-01-14 18:30"));
        for wrong in ["", "soon", "2027-13-01", "2027-01-14 25:00", "14 January", "2027-01-14 é"] {
            assert_eq!(moment(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn a_round_says_what_is_wrong_with_it() {
        let round = |waits| Round { waits, note: "a".into(), ..Round::default() };
        let now = "2026-12-31 14:00";
        assert_eq!(round(vec![letter("a@b.example")]).check(now), Ok(()));
        assert_eq!(round(vec![Wait::Day { at: "2027-01-01".into() }]).check(now), Ok(()));
        let everything =
            wait(json!({ "what": "told", "app": "mail", "event": "letter", "where": {} }));
        let over = Wait::Day { at: "2026-12-31 14:00".into() };
        for waits in [vec![], vec![everything], vec![over], vec![Wait::File { path: " ".into() }]] {
            assert!(round(waits.clone()).check(now).is_err(), "{waits:?}");
        }
        assert!(Round { note: " ".into(), ..round(vec![letter("a")]) }.check(now).is_err());
    }

    #[test]
    fn only_the_same_event_with_the_same_values_wakes() {
        let told = |fields: Value| serde_json::from_value::<BTreeMap<_, _>>(fields).unwrap();
        let fields = told(json!({ "from": "Claims@Polar.example", "thread": 7 }));
        assert!(letter("claims@polar.example").is_told("mail", "letter", &fields));
        assert!(!letter("claims@polar.example").is_told("mail", "sent", &fields));
        assert!(!letter("claims@polar.example").is_told("feeds", "letter", &fields));
        assert!(
            !letter("polar.example").is_told("mail", "letter", &fields),
            "a part is not enough"
        );
        let thread = wait(
            json!({ "what": "told", "app": "mail", "event": "letter", "where": { "thread": "7" } }),
        );
        assert!(thread.is_told("mail", "letter", &fields));
    }

    #[test]
    fn what_is_narrower_than_a_yes_needs_no_new_one() {
        let matter = Matter { agreed: vec![letter("a@b.example")], ..Matter::default() };
        let mut narrow = letter("a@b.example");
        if let Wait::Told { fields, .. } = &mut narrow {
            fields.insert("thread".into(), json!(3));
        }
        let day = Wait::Day { at: "2027-01-01".into() };
        let other = letter("c@d.example");
        assert_eq!(matter.new_waits(&[narrow, day, other.clone()]), [other]);
    }
}
