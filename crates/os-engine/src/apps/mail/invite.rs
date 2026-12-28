//! An invitation to a meeting, and the answer to it.

use os_core::mail::{Invite, Reply};
use os_core::{ButtonKind, Command, MailAction, TextStyle, Tone, UiNode, tr, tr_with};

use super::list::name_of;
use super::model::{Model, Notice, mail};
use crate::apps::widgets::{dim, row, spaced, text};

const REPLIES: [Reply; 3] = [Reply::Yes, Reply::Maybe, Reply::No];
const DAY: u64 = 24 * 60 * 60 * 1000;

impl Model {
    pub fn view_invite(&self, letter: i64, invite: &Invite) -> UiNode {
        let mut parts = vec![
            text(invite.title.clone(), TextStyle::Strong),
            text(self.when(invite), TextStyle::Normal),
        ];
        if !invite.place.trim().is_empty() {
            parts.push(dim(invite.place.clone()));
        }
        let organizer = name_of(&invite.organizer);
        if !organizer.is_empty() {
            let others = invite.guests.len().saturating_sub(1);
            parts.push(dim(match others {
                0 => tr_with("{name} invites you", &[("name", &organizer)]),
                _ => tr_with(
                    "{name} invites you and {count} more",
                    &[("name", &organizer), ("count", &others)],
                ),
            }));
        }
        if invite.cancelled {
            parts.push(text(tr("This meeting is cancelled."), TextStyle::Error));
        } else if !organizer.is_empty() {
            let answer = |(at, reply): (usize, &Reply)| UiNode::Button {
                id: format!("invite:{letter}.{at}"),
                label: reply_in_words(*reply).into(),
                kind: ButtonKind::Normal,
                disabled: false,
                icon: None,
                tip: tr("Sends your answer to the organizer").into(),
                active: invite.answered == Some(*reply),
                tone: Tone::Neutral,
            };
            parts.push(row(REPLIES.iter().enumerate().map(answer).collect()));
        }
        UiNode::Group { label: tr("Invitation").into(), children: vec![spaced(6, parts)] }
    }

    /// Such as `Friday, 8 Jan, 10:00 – 11:30`.
    fn when(&self, invite: &Invite) -> String {
        let (start, end) = (invite.starts_ms, invite.ends_ms);
        let times = &self.times;
        let mut words = if invite.all_day {
            // The end is the midnight after the last day.
            let last = end.saturating_sub(DAY / 2).max(start);
            if times.is_same_day(start, last) {
                times.day(start)
            } else {
                format!("{} – {}", times.day(start), times.day(last))
            }
        } else {
            match end {
                _ if end <= start => times.long(start),
                _ if times.is_same_day(start, end) => {
                    format!("{} – {}", times.long(start), times.clock(end))
                }
                _ => format!("{} – {}", times.long(start), times.long(end)),
            }
        };
        let often = [
            ("DAILY", tr("every day")),
            ("WEEKLY", tr("every week")),
            ("MONTHLY", tr("every month")),
            ("YEARLY", tr("every year")),
        ];
        if let Some((_, often)) =
            often.iter().find(|(name, _)| invite.repeats.contains(&format!("FREQ={name}")))
        {
            words = format!("{words}, {often}");
        }
        words
    }

    pub fn answer_invite(&mut self, letter: i64, answer: usize) -> Vec<Command> {
        let Some(reply) = REPLIES.get(answer).copied() else { return Vec::new() };
        self.notice = Some(Notice::of(tr("Sending your answer…")));
        vec![mail(MailAction::AnswerInvite { letter, reply })]
    }
}

/// The moments that an invitation needs in words.
pub fn moments(invite: &Invite) -> [u64; 3] {
    [invite.starts_ms, invite.ends_ms, invite.ends_ms.saturating_sub(DAY / 2)]
}

pub fn reply_in_words(reply: Reply) -> &'static str {
    match reply {
        Reply::Yes => tr("Yes"),
        Reply::Maybe => tr("Maybe"),
        Reply::No => tr("No"),
    }
}
