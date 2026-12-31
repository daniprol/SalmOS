//! "If nobody answers": the letter comes back on a day that the person chose, with a reminder that is ready to send.
//!
//! The reminder is a fixed text, so it needs no model, and nobody but the person sends it. The engine behind
//! [`os_core::Mail`] waits for the answer and brings the letter back.

use os_core::mail::{Draft, Letter, MailChange, Reminder};
use os_core::{ButtonKind, Command, Message, TextStyle, UiNode, tr, tr_with};

use super::model::{Model, Next, Page, TimeFor};
use super::times::{Later, in_the_morning};
use super::writing::Writing;
use crate::apps::widgets::{button, dim, row, text};

const DAYS: [u64; 3] = [3, 7, 14];

impl Model {
    /// The menu beside Send. It says the day when there is one.
    pub fn view_if_silent(&self, writing: &Writing) -> UiNode {
        let label = match writing.draft.remind_ms {
            Some(at_ms) => tr_with("Comes back: {time}", &[("time", &self.times.day(at_ms))]),
            None => tr("If nobody answers").into(),
        };
        let mut items =
            vec![tr("In 3 days"), tr("In a week"), tr("In two weeks"), "-", tr("Choose a day…")];
        if writing.draft.remind_ms.is_some() {
            items.push(tr("Don't bring it back"));
        }
        let items = items.into_iter().map(String::from).collect();
        UiNode::Menu { id: "if_silent".into(), label, items, icons: Vec::new() }
    }

    /// What will happen, below the buttons.
    pub fn explain_silence(&self, writing: &Writing) -> Option<UiNode> {
        writing.draft.remind_ms?;
        Some(dim(tr(
            "If nobody has answered by then, your letter is on top of your inbox again, with a reminder that you can send.",
        )))
    }

    /// An entry of that menu.
    pub fn use_if_silent(&mut self, msg: &Message) -> Vec<Command> {
        match msg.index("index") {
            Some(index) if index < DAYS.len() => self.wait_until(in_the_morning(DAYS[index])),
            Some(5) => {
                let Some(writing) = self.writing() else { return Vec::new() };
                writing.draft.remind_ms = None;
                writing.save()
            }
            Some(_) => {
                self.asks_time = Some(TimeFor::Answer);
                Vec::new()
            }
            None => Vec::new(),
        }
    }

    fn wait_until(&mut self, later: Later) -> Vec<Command> {
        let at_ms = self.times.moment(later);
        self.times.learn([at_ms]);
        let Some(writing) = self.writing() else { return Vec::new() };
        (writing.draft.remind_ms, writing.doubt) = (Some(at_ms), None);
        writing.save()
    }

    /// The question for another day.
    pub fn view_day_question(&self) -> UiNode {
        row(vec![
            dim(tr("Until which day should there be an answer?")),
            UiNode::DateInput {
                id: "typed_day".into(),
                value: String::new(),
                placeholder: String::new(),
                min: Some(self.times.tomorrow()),
                max: None,
            },
            button("no_time", tr("Cancel"), true),
        ])
    }

    pub fn type_day(&mut self, msg: &Message) -> Vec<Command> {
        let later = msg.text("value").and_then(|day| self.times.typed_day(day));
        let Some(later) = later.filter(|_| self.asks_time == Some(TimeFor::Answer)) else {
            return Vec::new();
        };
        self.asks_time = None;
        self.wait_until(later)
    }

    /// Below a letter of the person in the conversation that they read.
    pub fn view_reminder(&self, letter: &Letter, reminder: Reminder) -> UiNode {
        if reminder.is_back {
            let words = tr_with(
                "Nobody has answered since {date}",
                &[("date", &self.times.date_at(letter.at_ms))],
            );
            let mut parts = vec![text(words, TextStyle::Strong)];
            // While it is on the screen, it needs no button.
            if !matches!(self.page, Page::Write(_)) {
                parts.push(UiNode::button("remind", tr("Write a reminder"), ButtonKind::Primary));
            }
            return row(parts);
        }
        let day = self.times.day(reminder.at_ms);
        row(vec![
            dim(tr_with("If nobody answers, it comes back: {day}", &[("day", &day)])),
            UiNode::button("stop_waiting", tr("Don't bring it back"), ButtonKind::Plain),
        ])
    }

    pub fn stop_waiting(&mut self) -> Vec<Command> {
        let Some(open) = &self.open else { return Vec::new() };
        vec![self.change_of(vec![open.thread], MailChange::StopWaiting, Vec::new())]
    }

    /// The person opens a conversation that is only back because nobody answered. The next thing to do is the reminder.
    pub fn begin_reminder(&mut self, thread: i64) {
        let is_back = self.row(thread).and_then(|row| row.hint.as_ref());
        if matches!(is_back, Some(os_core::mail::MailHint::Remind { .. })) && !self.is_guest {
            self.begins = Some((thread, Next::Remind));
        }
    }

    /// The letter that nobody answered, in the conversation that is open.
    pub fn unanswered(&self) -> Option<&Letter> {
        let is_back = |letter: &&Letter| letter.reminder.is_some_and(|it| it.is_back);
        self.open.as_ref()?.letters.iter().find(is_back)
    }

    /// Puts the fixed words into the answer that the engine made, if it is for a reminder. It is only on the disk once
    /// the person changes something.
    pub fn write_reminder(&mut self, draft: &mut Draft) {
        let letter = self.unanswered().filter(|it| Some(it.id) == self.reminds);
        let Some(at_ms) = letter.filter(|it| Some(it.id) == draft.answers).map(|it| it.at_ms)
        else {
            return;
        };
        self.reminds = None;
        let date = self.times.date_at(at_ms);
        draft.body = tr_with(
            "Hello,\n\nI have not heard from you yet. Did you get my letter from {date}?",
            &[("date", &date)],
        );
    }

    /// The day that an agent wants, such as `2027-01-07`. An empty text takes it out again.
    pub fn day_for_agent(&mut self, day: &str) -> Result<Option<u64>, String> {
        if day.trim().is_empty() {
            return Ok(None);
        }
        let later = self.times.typed_day(day);
        let later =
            later.ok_or("`if_nobody_answers` has to be a day after today, such as `2027-01-07`")?;
        let at_ms = self.times.moment(later);
        self.times.learn([at_ms]);
        Ok(Some(at_ms))
    }
}
