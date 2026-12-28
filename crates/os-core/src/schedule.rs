//! What the agent does by itself at a certain time.

use serde::{Deserialize, Serialize};

use crate::error::OsError;
use crate::foreign::Source;
use crate::language::{tr, tr_with};
use crate::run::Outcome;

/// The longest request that a person can still read in a permission question.
const MAX_PROMPT: usize = 1000;

/// A request that the agent gets again and again, or once.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ScheduledTask {
    pub id: u64,
    #[serde(flatten)]
    pub plan: Plan,
    pub on: bool,
    /// When it runs next. `None` while it is off.
    pub next_ms: Option<u64>,
    pub last: Option<LastRun>,
    /// What the agent that proposed it had read that is not from the person.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub foreign: Vec<Source>,
}

/// What to do, and when. The fields are those of the message `os.schedule`.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Plan {
    /// What the agent is asked.
    pub prompt: String,
    #[serde(default)]
    pub repeat: Repeat,
    /// Such as `08:30`, where the person is. Of a task for every hour only the minutes count.
    pub time: String,
    /// For `weekly`, and for `once` when it is not the next time that the clock shows `time`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub day: Option<Day>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Repeat {
    #[default]
    Once,
    Hourly,
    Daily,
    /// Monday to Friday.
    Weekdays,
    Weekly,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Day {
    Monday,
    Tuesday,
    Wednesday,
    Thursday,
    Friday,
    Saturday,
    Sunday,
}

impl Day {
    /// As it stands in a sentence.
    pub fn name(self) -> &'static str {
        match self {
            Day::Monday => tr("Monday"),
            Day::Tuesday => tr("Tuesday"),
            Day::Wednesday => tr("Wednesday"),
            Day::Thursday => tr("Thursday"),
            Day::Friday => tr("Friday"),
            Day::Saturday => tr("Saturday"),
            Day::Sunday => tr("Sunday"),
        }
    }
}

/// How a task went the last time.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LastRun {
    pub at_ms: u64,
    pub outcome: Outcome,
    /// The agent's answer.
    pub reply: String,
}

impl Plan {
    /// Whether it makes sense, with a reason when it doesn't.
    pub fn check(&self) -> Result<(), OsError> {
        let problem = if self.prompt.trim().is_empty() {
            tr("say what the agent should do")
        } else if self.prompt.chars().count() > MAX_PROMPT {
            tr(
                "the request is too long. Put the details into a file, and tell the agent to read it",
            )
        } else if self.clock_time().is_none() {
            tr("write the time as 08:30")
        } else if self.repeat == Repeat::Weekly && self.day.is_none() {
            tr("a weekly task needs a `day`, such as `monday`")
        } else {
            return Ok(());
        };
        Err(OsError::Invalid(problem.into()))
    }

    /// The hour and the minute.
    pub fn clock_time(&self) -> Option<(u32, u32)> {
        let (hour, minute) = self.time.split_once(':')?;
        let (hour, minute) = (hour.parse().ok()?, minute.parse().ok()?);
        (hour < 24 && minute < 60).then_some((hour, minute))
    }

    /// Such as `Every Monday at 08:30`.
    pub fn when(&self) -> String {
        let (hour, minute) = self.clock_time().unwrap_or_default();
        let time = format!("{hour:02}:{minute:02}");
        match (self.repeat, self.day) {
            (Repeat::Once, Some(day)) => {
                tr_with("Once on {day} at {time}", &[("day", &day.name()), ("time", &time)])
            }
            (Repeat::Once, None) => tr_with("Once at {time}", &[("time", &time)]),
            (Repeat::Hourly, _) if minute == 0 => tr("Every hour").into(),
            (Repeat::Hourly, _) => {
                tr_with("Every hour, {minute} minutes past", &[("minute", &minute)])
            }
            (Repeat::Daily, _) => tr_with("Every day at {time}", &[("time", &time)]),
            (Repeat::Weekdays, _) => tr_with("Monday to Friday at {time}", &[("time", &time)]),
            (Repeat::Weekly, Some(day)) => {
                tr_with("Every {day} at {time}", &[("day", &day.name()), ("time", &time)])
            }
            (Repeat::Weekly, None) => tr_with("Every week at {time}", &[("time", &time)]),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plan(repeat: Repeat, time: &str, day: Option<Day>) -> Plan {
        Plan { prompt: "tidy up".into(), repeat, time: time.into(), day }
    }

    #[test]
    fn a_plan_says_when_it_runs() {
        for (repeat, time, day, words) in [
            (Repeat::Once, "8:05", None, "Once at 08:05"),
            (Repeat::Hourly, "00:00", None, "Every hour"),
            (Repeat::Hourly, "13:15", None, "Every hour, 15 minutes past"),
            (Repeat::Weekdays, "08:00", None, "Monday to Friday at 08:00"),
            (Repeat::Weekly, "23:59", Some(Day::Friday), "Every Friday at 23:59"),
        ] {
            let plan = plan(repeat, time, day);
            assert_eq!(plan.check(), Ok(()));
            assert_eq!(plan.when(), words);
        }
    }

    #[test]
    fn a_plan_that_makes_no_sense_says_why() {
        for (plan, reason) in [
            (plan(Repeat::Daily, "24:00", None), "08:30"),
            (plan(Repeat::Daily, "8", None), "08:30"),
            (plan(Repeat::Weekly, "08:00", None), "day"),
            (Plan { prompt: " ".into(), ..plan(Repeat::Daily, "08:00", None) }, "what the agent"),
            (Plan { prompt: "a".repeat(1001), ..plan(Repeat::Once, "8:00", None) }, "too long"),
        ] {
            let error = plan.check().unwrap_err().to_string();
            assert!(error.contains(reason), "{error}");
        }
    }
}
