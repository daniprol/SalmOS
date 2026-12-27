//! What went between the person and others, in words. The newest is on top.

use std::collections::BTreeMap;
use std::fmt::Display;

use os_core::{Answer, Circle, Talk, TalkKind, TextStyle, UiNode, tr, tr_with};

use crate::apps::file_manager::day_text;
use crate::apps::widgets::{button, dim, row, spaced, text};
use crate::lua::local_times;

/// More is only in the way.
const MAX_SHOWN: usize = 30;

/// Moments in the words of the person's clock. It is slow to ask for them each time.
#[derive(Default)]
pub struct Times(BTreeMap<u64, String>);

impl Times {
    pub fn learn(&mut self, talks: &[Talk]) {
        let new: Vec<u64> =
            talks.iter().map(|it| it.at_ms).filter(|it| !self.0.contains_key(it)).collect();
        if !new.is_empty() {
            let times = local_times(&new).unwrap_or_default();
            self.0.extend(new.into_iter().zip(times.iter().map(|time| day_text(time))));
        }
    }

    fn of(&self, at_ms: u64) -> &str {
        self.0.get(&at_ms).map_or("", String::as_str)
    }
}

/// `talks` begin with the oldest.
pub fn view<'a>(
    talks: impl DoubleEndedIterator<Item = &'a Talk>,
    circle: &Circle,
    times: &Times,
) -> UiNode {
    let shown: Vec<UiNode> =
        talks.rev().take(MAX_SHOWN).map(|talk| one(talk, circle, times)).collect();
    if shown.is_empty() { dim(tr("Nothing yet.")) } else { spaced(20, shown) }
}

fn one(talk: &Talk, circle: &Circle, times: &Times) -> UiNode {
    let name = circle.contact(&talk.with).map_or("", |it| it.card.name.as_str());
    let names = &[("name", &name as &dyn Display)];
    let (what, words) = match (&talk.what, talk.from_me) {
        (TalkKind::Said { text }, true) => (tr("You").into(), text.as_str()),
        (TalkKind::Said { text }, false) => (name.to_string(), text.as_str()),
        (TalkKind::Asked { question, .. }, true) if talk.run.is_some() => {
            (tr_with("Your agent asked {name}'s agent", names), question.as_str())
        }
        (TalkKind::Asked { question, .. }, true) => {
            (tr_with("You asked {name}'s agent", names), question.as_str())
        }
        (TalkKind::Asked { question, .. }, false) => {
            (tr_with("{name}'s agent asked", names), question.as_str())
        }
        (TalkKind::Invited { title, .. }, true) => {
            (tr_with("You invited {name} to", names), title.as_str())
        }
        (TalkKind::Invited { title, .. }, false) => {
            (tr_with("{name} invited you to", names), title.as_str())
        }
        (TalkKind::Gave { package }, true) => {
            (tr_with("You sent {name} the app", names), package.name.as_str())
        }
        (TalkKind::Gave { package }, false) => {
            (tr_with("{name} sent you the app", names), package.name.as_str())
        }
    };
    let head = format!("{what} · {}", times.of(talk.at_ms));
    let mut parts = vec![dim(head), text(words, TextStyle::Normal)];
    if let (TalkKind::Invited { .. }, false) = (&talk.what, talk.from_me) {
        parts.push(row(vec![button(&format!("person_join:{}", talk.id), tr("Open"), true)]));
    }
    if let (TalkKind::Gave { .. }, false) = (&talk.what, talk.from_me) {
        let look = format!("person_look:{}", talk.id);
        parts.push(row(vec![button(&look, tr("Look at it"), true)]));
    }
    match talk.answer() {
        _ if talk.problem.is_some() => {}
        None => {}
        Some(Answer::Given { text: answer, sources }) => {
            parts.push(text(format!("→ {answer}"), TextStyle::Strong));
            if !sources.is_empty() {
                parts.push(dim(tr_with("From {files}", &[("files", &sources.join(", "))])));
            }
        }
        Some(Answer::Refused) => parts.push(dim(tr("No answer"))),
        Some(Answer::Waits) if talk.from_me => {
            parts.push(dim(tr_with("Waits for {name}", names)));
        }
        Some(Answer::Waits) => parts.push(dim(tr("Waits for you"))),
        Some(Answer::Open) => parts.push(dim(tr("No answer yet"))),
    }
    if let Some(problem) = &talk.problem {
        parts.push(text(
            tr_with("It did not get there: {reason}", &[("reason", problem)]),
            TextStyle::Error,
        ));
    }
    spaced(4, parts)
}
