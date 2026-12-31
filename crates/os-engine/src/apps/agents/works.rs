//! The page Work: what the agent goes on with by itself for days or weeks, see [`os_core::matter`]. One work is also a
//! part for other windows, where the person follows it, answers and stops it.

use os_core::ui::{Stage, StepItem};
use os_core::{
    ButtonKind, Command, Happened, IconName, Matter, MatterState, Message, SystemInfo, TextStyle,
    UiNode, Wait, tr, tr_with,
};
use serde_json::{Value, json};

use crate::apps::widgets::{
    button, column, dim, icon_list, input, noted_list, row, scroll, section, send, split, steps,
    text,
};
use crate::harness::cut_line;
use crate::lua::local_times;

/// What the page and the part understand.
pub(super) const MESSAGES: [&str; 6] =
    ["answer", "go_on", "pick_work", "see_window", "stop_work", "take_a_break"];
/// How many things that happened show.
const MAX_SHOWN: usize = 30;
/// So much of the words of the agent is enough to know which ones are meant.
const MAX_LINE: usize = 60;

#[derive(Default)]
pub(super) struct Works {
    /// Newest first, and those that are over at the end.
    all: Vec<Matter>,
    /// The ids and titles of the apps.
    titles: Vec<(String, String)>,
    /// The one that the person chose on the page.
    picked: Option<u64>,
    /// The window around this app, when it is only the part `work`.
    window: Option<String>,
    /// What the person writes to the agent.
    answer: String,
    /// The person pressed Stop once.
    is_stopping: bool,
}

impl Works {
    pub fn observe(&mut self, system: &SystemInfo) {
        self.all = system.matters.iter().rev().cloned().collect();
        self.all.sort_by_key(|matter| matter.state == MatterState::Over);
        self.titles = system.apps.iter().map(|it| (it.id.clone(), it.title.clone())).collect();
    }

    /// The OS says which window this is a part of, in the id of the part: `claim/work`.
    pub fn be_part(&mut self, msg: &Message) {
        let window = msg.window_id.split('/').next().unwrap_or_default();
        self.window = Some(window.into());
        self.picked = msg.text("show").and_then(|show| show.trim().parse().ok());
    }

    pub fn is_part(&self) -> bool {
        self.window.is_some()
    }

    /// How many need the person.
    pub fn needy(&self) -> usize {
        self.all.iter().filter(|matter| matter.needs_person()).count()
    }

    pub fn state_json(&self) -> Value {
        let all: Vec<Value> = self.all.iter().map(Matter::in_brief).collect();
        json!({ "all": all, "picked": self.shown().map(|matter| matter.id) })
    }

    fn shown(&self) -> Option<&Matter> {
        let picked = self.all.iter().find(|matter| Some(matter.id) == self.picked);
        match &self.window {
            Some(window) => {
                picked.or_else(|| self.all.iter().find(|matter| matter.window == *window))
            }
            None => picked.or_else(|| self.all.first()),
        }
    }

    pub fn handle(&mut self, msg: &Message) -> Option<Command> {
        // Only the person decides about it, and nobody else writes in their place.
        if !msg.actor.is_owner() {
            return None;
        }
        if msg.msg_type == "pick_work" {
            let matter = msg.index("index").and_then(|index| self.all.get(index));
            self.picked = matter.map(|matter| matter.id);
            (self.answer, self.is_stopping) = (String::new(), false);
            return None;
        }
        let id = self.shown()?.id;
        let decide = |what: &str| Some(send("os.matter", json!({ "id": id, "do": what })));
        let was_stopping = std::mem::take(&mut self.is_stopping);
        match msg.msg_type.as_str() {
            "answer" => {
                if let Some(value) = msg.text("value") {
                    self.answer = value.into();
                }
                // Typing sends nothing yet.
                if msg.text("value").is_some() && msg.payload["submit"] != true {
                    return None;
                }
                let words = std::mem::take(&mut self.answer);
                let words = words.trim();
                (!words.is_empty())
                    .then(|| send("os.answer_matter", json!({ "id": id, "value": words })))
            }
            "go_on" => decide("resume"),
            "take_a_break" => decide("pause"),
            "see_window" => decide("show"),
            "stop_work" if was_stopping => decide("stop"),
            "stop_work" => {
                self.is_stopping = true;
                None
            }
            _ => None,
        }
    }

    /// The whole page, with the list at the left.
    pub fn content(&self) -> Vec<UiNode> {
        let Some(shown) = self.shown() else {
            return vec![column(vec![
                text(tr("Nothing goes on by itself"), TextStyle::Heading),
                dim(tr(
                    "Give the agent something that takes days or weeks, such as a claim, and tell it to go on \
                        until it is done. It asks you once what it may wait for.",
                )),
            ])];
        };
        let rows = self.all.iter().map(|matter| (icon_of(matter), matter.title.clone()));
        let index = self.all.iter().position(|matter| matter.id == shown.id);
        let list = icon_list("pick_work", rows, index);
        vec![split(0.3, list, self.about(shown))]
    }

    /// Only the one work that belongs to the window around it.
    pub fn view_part(&self) -> UiNode {
        match self.shown() {
            Some(matter) => self.about(matter),
            None => {
                dim(tr("How far the agent is shows here, as soon as you let it go on by itself"))
            }
        }
    }

    fn about(&self, matter: &Matter) -> UiNode {
        let state = matter.state_in_words();
        // The window around it has a title already.
        let mut parts = match self.is_part() {
            true if matter.needs.is_empty() => vec![text(state, TextStyle::Strong)],
            true => Vec::new(),
            false => vec![row(vec![
                text(&matter.title, TextStyle::Heading),
                text(state, TextStyle::Dim),
            ])],
        };
        if !matter.needs.is_empty() {
            parts.push(section(tr("You are needed"), vec![text(&matter.needs, TextStyle::Normal)]));
        } else if matter.state == MatterState::Over && !matter.said.is_empty() {
            parts.push(text(&matter.said, TextStyle::Normal));
        }
        if matter.state != MatterState::Over {
            let can_send = !self.answer.trim().is_empty();
            parts.push(row(vec![
                input("answer", &self.answer, tr("Say something about this work")),
                button("answer", tr("Send"), can_send),
            ]));
        }
        // The agent doesn't tick off the last ones when it ends the work. What came of it is in `said`.
        let is_done = matter.state != MatterState::Over || matter.steps.iter().all(|it| it.done);
        if !matter.steps.is_empty() && is_done {
            parts.push(section(tr("Steps"), vec![steps("", plan_of(matter), None)]));
        }
        if !matter.waits.is_empty() && matter.state != MatterState::Working {
            let lines = matter.waits.iter().map(|wait| {
                let icon = match wait {
                    Wait::Day { .. } => IconName::Clock,
                    Wait::Told { .. } => IconName::Bell,
                    Wait::File { .. } => IconName::File,
                };
                (icon, self.in_words(wait), String::new())
            });
            let list = noted_list(lines);
            parts.push(section(tr("It goes on when"), vec![list]));
        }
        parts.push(self.tools(matter));
        parts.push(section(tr("What happened"), vec![self.events(matter)]));
        scroll(&format!("work:{}", matter.id), parts)
    }

    fn tools(&self, matter: &Matter) -> UiNode {
        let mut tools = Vec::new();
        if !self.is_part() {
            tools.push(button("see_window", tr("Show its window"), matter.saved.is_some()));
        }
        match matter.state {
            MatterState::Over => {}
            MatterState::Paused => {
                tools.push(UiNode::button("go_on", tr("Go on"), ButtonKind::Primary));
            }
            _ => tools.push(button("take_a_break", tr("Pause"), true)),
        }
        if matter.state != MatterState::Over {
            let (words, kind) = if self.is_stopping {
                (tr("Stop for good"), ButtonKind::Primary)
            } else {
                (tr("Stop"), ButtonKind::Normal)
            };
            tools.push(UiNode::button("stop_work", words, kind));
        }
        row(tools)
    }

    /// The newest first, each with the day and the time.
    fn events(&self, matter: &Matter) -> UiNode {
        let latest: Vec<_> = matter.events.iter().rev().take(MAX_SHOWN).collect();
        let moments: Vec<u64> = latest.iter().map(|event| event.at_ms).collect();
        let times = local_times(&moments).unwrap_or_default();
        let lines = latest.iter().zip(times).map(|(event, time)| {
            let line = format!("{time}  {}", self.happened(&event.what));
            text(line, TextStyle::Dim)
        });
        column(lines.collect())
    }

    fn happened(&self, what: &Happened) -> String {
        match what {
            Happened::Began => tr("You let the agent go on by itself").into(),
            Happened::Woke { wait } => match wait {
                Wait::Day { .. } => tr("The day came that it waited for").into(),
                _ => tr_with("It went on: {what}", &[("what", &self.in_words(wait))]),
            },
            Happened::Did { what } => what.clone(),
            Happened::Asked { what } => {
                tr_with("It told you: {what}", &[("what", &cut_line(what, MAX_LINE))])
            }
            Happened::Answered => tr("You said something about it").into(),
            Happened::Paused => tr("Paused").into(),
            Happened::WentOn => tr("You let it go on").into(),
            Happened::Failed { problem } => {
                tr_with("It didn't work: {problem}", &[("problem", problem)])
            }
            Happened::Ended => tr("Over").into(),
        }
    }

    fn in_words(&self, wait: &Wait) -> String {
        let title = match wait {
            Wait::Told { app, .. } => {
                let known = self.titles.iter().find(|(id, _)| id == app);
                known.map_or(app.as_str(), |(_, title)| title)
            }
            _ => "",
        };
        wait.in_words(title)
    }
}

/// The first step that is not done is where it is now.
fn plan_of(matter: &Matter) -> Vec<StepItem> {
    let next = matter.steps.iter().position(|step| !step.done);
    let now = match matter.state {
        MatterState::Working => Stage::Working,
        MatterState::Paused => Stage::Paused,
        MatterState::Over => Stage::Stopped,
        MatterState::Waiting if matter.needs_person() => Stage::Asking,
        MatterState::Waiting => Stage::Waiting,
    };
    let item = |(index, step): (usize, &os_core::PlanItem)| {
        let stage = match step.done {
            true => Stage::Done,
            false if Some(index) == next => now,
            false => Stage::Waiting,
        };
        StepItem { stage, label: step.text.clone(), ..StepItem::default() }
    };
    matter.steps.iter().enumerate().map(item).collect()
}

fn icon_of(matter: &Matter) -> IconName {
    match matter.state {
        MatterState::Over => IconName::Check,
        MatterState::Paused => IconName::Pause,
        _ if matter.needs_person() => IconName::Bell,
        _ => IconName::Clock,
    }
}
