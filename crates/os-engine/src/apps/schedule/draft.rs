//! The form for a task, and what is written in it.

use os_core::{Day, Message, OsError, Plan, Repeat, TextStyle, UiNode, to_translate, tr, tr_with};
use serde::Serialize;

use crate::apps::widgets::{input, row, text};
use crate::question::capitalized;

const REPEATS: [(Repeat, &str); 5] = [
    (Repeat::Once, to_translate("Once")),
    (Repeat::Hourly, to_translate("Every hour")),
    (Repeat::Daily, to_translate("Every day")),
    (Repeat::Weekdays, to_translate("On weekdays")),
    (Repeat::Weekly, to_translate("Every week")),
];
const DAYS: [Day; 7] = [
    Day::Monday,
    Day::Tuesday,
    Day::Wednesday,
    Day::Thursday,
    Day::Friday,
    Day::Saturday,
    Day::Sunday,
];

#[derive(Serialize)]
pub struct Draft {
    /// `None` for a new task.
    pub id: Option<u64>,
    pub plan: Plan,
}

impl Draft {
    pub fn is_complete(&self) -> bool {
        self.plan.check().is_ok()
    }

    pub fn edit(&mut self, msg: &Message) {
        let (value, index) = (msg.text("value"), msg.index("index"));
        let plan = &mut self.plan;
        match (msg.msg_type.as_str(), value, index) {
            ("prompt", Some(value), _) => plan.prompt = value.into(),
            ("time", Some(value), _) => plan.time = value.into(),
            ("repeat", _, Some(index)) => {
                let Some((repeat, _)) = REPEATS.get(index) else { return };
                plan.repeat = *repeat;
                plan.day = (*repeat == Repeat::Weekly).then_some(Day::Monday);
            }
            ("day", _, Some(index)) => {
                if let Some(day) = days(plan.repeat).get(index) {
                    plan.day = *day;
                }
            }
            _ => {}
        }
    }

    pub fn view(&self) -> Vec<UiNode> {
        let Plan { prompt, repeat, time, day } = &self.plan;
        let mut words = input("prompt", prompt, tr("What should the agent do?"));
        if let UiNode::Input { rows, .. } = &mut words {
            *rows = 4;
        }
        let repeats = REPEATS.map(|(_, name)| tr(name).into()).to_vec();
        let selected_index = REPEATS.iter().position(|(it, _)| it == repeat).unwrap_or(0);
        let mut when =
            vec![UiNode::Select { id: "repeat".into(), options: repeats, selected_index }];
        if matches!(repeat, Repeat::Once | Repeat::Weekly) {
            let days = days(*repeat);
            let name = |day: &Option<Day>| {
                day.map_or(tr("Next time").into(), |day| capitalized(day.name()))
            };
            when.push(UiNode::Select {
                id: "day".into(),
                options: days.iter().map(name).collect(),
                selected_index: days.iter().position(|it| it == day).unwrap_or(0),
            });
        }
        when.push(input("time", time, "08:30"));
        let mut children = vec![words, row(when)];
        // Nobody has made a mistake before the first word.
        if let (Err(OsError::Invalid(problem)), false) = (self.plan.check(), prompt.is_empty()) {
            children.push(text(capitalized(&problem), TextStyle::Error));
        }
        children
    }
}

/// The days to choose from. A task for once can also be for the next time that it is that late.
fn days(repeat: Repeat) -> Vec<Option<Day>> {
    let any = (repeat == Repeat::Once).then_some(None);
    any.into_iter().chain(DAYS.map(Some)).collect()
}

/// How often a task runs, without its time.
pub fn how_often(plan: &Plan) -> String {
    match (plan.repeat, plan.day) {
        (Repeat::Weekly, Some(day)) => tr_with("Every {day}", &[("day", &day.name())]),
        (repeat, _) => {
            let known = REPEATS.iter().find(|(it, _)| *it == repeat);
            known.map_or("", |(_, name)| tr(name)).into()
        }
    }
}
