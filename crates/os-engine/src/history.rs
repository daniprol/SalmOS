//! Undo, redo and time travel.
//!
//! The history is one line of changes for the whole desktop, with a position: the changes
//! before it are in effect, the ones after it were undone and can be redone until a person does
//! something new. What happens by itself never ends that undone future: see
//! [`History::keeps_future`].
//!
//! This file keeps the line of changes. `travel` moves the desktop along it, `revert` finds out what
//! can be taken back while later changes stay, and `labels` has the words that people read.

mod labels;
pub(crate) mod revert;
#[cfg(test)]
mod tests;
mod travel;

use std::ops::Range;

use os_core::{
    Actor, AppState, Change, ChangeInfo, ChangeKind, EventRecord, EventStore, Message, OsError,
};

use crate::harness::agent;
pub(crate) use labels::{TOOK_BACK, closed_label, file_label, patch_label, took_back_label};
pub(crate) use travel::{HISTORY_CHANGED, in_the_past};

/// Keystrokes that are closer together than this are one change.
pub(crate) const TYPING_PAUSE_MS: u64 = 1500;
/// Every change holds the texts from before and after it, so there must be an end.
const MAX_CHANGES: usize = 1000;

/// Who does something, and for which run if it is the agent.
#[derive(Debug, Clone, PartialEq)]
pub struct Author {
    pub actor: Actor,
    pub run: Option<String>,
}

impl Author {
    /// The agent, while it works on this run.
    pub(crate) fn run(id: &str) -> Self {
        Author { actor: agent(), run: Some(id.into()) }
    }
}

/// Everybody who does something for no run.
impl From<Actor> for Author {
    fn from(actor: Actor) -> Self {
        Author { actor, run: None }
    }
}

/// One thing that somebody did, with everything that came from it. A click that opens a file is
/// one step, although the text arrives later in a message of its own.
#[derive(Debug, Clone, PartialEq)]
pub struct Step {
    /// The event that started it.
    pub seq: u64,
    pub actor: Actor,
    pub label: String,
    /// What the agent did it for.
    pub why: Option<String>,
    /// The run of the agent that it is a part of.
    pub run: Option<String>,
    /// A timer did it.
    pub from_timer: bool,
}

impl Step {
    /// `title` is the title of the app that got the message.
    pub fn new(event: &EventRecord, title: &str, from_timer: bool) -> Self {
        let label = labels::app_label(title, &event.message);
        let (seq, actor) = (event.seq, event.message.actor.clone());
        Step { seq, actor, label, why: None, run: None, from_timer }
    }
}

pub struct History {
    changes: Vec<Change>,
    position: usize,
    /// The person went back and then asked the agent for something, which is a new start.
    goes_on: bool,
    /// Grows with every change to the line of changes or to the position. Never 0.
    version: u64,
}

impl History {
    pub fn load(store: &dyn EventStore, position: Option<usize>) -> Result<Self, OsError> {
        let changes = store.changes()?;
        let position = position.unwrap_or(changes.len()).min(changes.len());
        Ok(History { changes, position, goes_on: false, version: 1 })
    }

    /// How many changes are in effect.
    pub fn position(&self) -> usize {
        self.position
    }

    /// The position before the first change that came after the event `seq`.
    pub fn after(&self, seq: u64) -> usize {
        let later = self.changes[..self.position].iter().position(|change| change.seq > seq);
        later.unwrap_or(self.position)
    }

    /// The changes between two positions.
    pub fn part(&self, range: Range<usize>) -> &[Change] {
        self.changes.get(range).unwrap_or_default()
    }

    /// What people can read about every change, oldest first. It is asked for after each message, so it must not
    /// copy whole changes: they hold the data of their app from before and after.
    pub fn infos(&self) -> Vec<ChangeInfo> {
        let info = |change: &Change| ChangeInfo {
            seq: change.seq,
            at_ms: change.at_ms,
            actor: change.actor.clone(),
            label: change.label.clone(),
            why: change.why.clone(),
        };
        self.changes.iter().map(info).collect()
    }

    /// Whether some changes are undone now.
    pub fn is_in_the_past(&self) -> bool {
        self.position < self.changes.len()
    }

    /// Whether the person is looking at the past. Then agents, timers and guests must not end the
    /// undone future: they can't change anything that would be in the history.
    pub fn keeps_future(&self) -> bool {
        self.is_in_the_past() && !self.goes_on
    }

    /// Whether everything that is undone now was done by `actor`.
    pub fn is_future_of(&self, actor: &Actor) -> bool {
        self.changes[self.position..].iter().all(|change| change.actor == *actor)
    }

    /// The person asked the agent for something new. Now its changes count like their own.
    pub fn go_on(&mut self) {
        self.goes_on = true;
    }

    /// Whether undo could reach something in a window with this id.
    pub fn knows_window(&self, window_id: &str) -> bool {
        self.changes.iter().any(|change| change.window_id == window_id)
    }

    /// Whether a run changed something after the event `seq`, also when that is undone now.
    pub fn knows_run(&self, run: &str, seq: u64) -> bool {
        self.changes.iter().any(|it| it.seq > seq && it.run.as_deref() == Some(run))
    }

    /// The run that did the latest step, if that is `seq`. An app that saves by itself after the
    /// change of an agent goes on with it, although a timer belongs to no run.
    fn run_of_latest(&self, seq: u64) -> Option<&str> {
        let latest = self.changes[..self.position].last()?;
        let is_it = latest.seq == seq && !matches!(latest.kind, ChangeKind::Reverted { .. });
        latest.run.as_deref().filter(|_| is_it)
    }

    /// Adds a change. Whatever was undone can't be redone after this.
    pub fn push(&mut self, store: &mut dyn EventStore, change: Change) -> Result<(), OsError> {
        self.end_future(store)?;
        self.version += 1;
        store.push_change(&change)?;
        self.changes.push(change);
        self.position += 1;
        if self.changes.len() > MAX_CHANGES { self.forget_oldest(store) } else { Ok(()) }
    }

    /// What was undone can't be redone after this.
    pub fn end_future(&mut self, store: &mut dyn EventStore) -> Result<(), OsError> {
        if self.is_in_the_past() {
            store.truncate_changes(self.position)?;
            self.changes.truncate(self.position);
            self.version += 1;
        }
        Ok(())
    }

    /// Adds a change that took a while to its own step, although others came after that. The undone
    /// future stays.
    pub fn insert(&mut self, store: &mut dyn EventStore, change: Change) -> Result<(), OsError> {
        let step = self.changes[..self.position].iter().rposition(|it| it.seq <= change.seq);
        let index = step.map_or(0, |index| index + 1);
        if index == self.changes.len() {
            return self.push(store, change);
        }
        for (at, later) in self.changes.iter_mut().enumerate().skip(index) {
            if let ChangeKind::Reverted { ago, .. } = &mut later.kind {
                // It took back the change `ago` places before it. When that one is before the new
                // change, the new one comes in between, and the distance grows by one.
                let taken_back_at = at.saturating_sub(*ago);
                if taken_back_at < index {
                    *ago += 1;
                }
            }
        }
        self.changes.insert(index, change);
        self.position += 1;
        self.version += 1;
        self.save_from(store, index)
    }

    /// Forgets a tenth of the history, so that this doesn't happen at every change. A step is
    /// forgotten as a whole or not at all.
    fn forget_oldest(&mut self, store: &mut dyn EventStore) -> Result<(), OsError> {
        let at_least = MAX_CHANGES / 10;
        let last = self.changes[at_least - 1].seq;
        let more = self.changes[at_least..].iter().take_while(|change| change.seq == last).count();
        store.drop_oldest_changes(at_least + more)?;
        self.changes.drain(..at_least + more);
        self.position -= at_least + more;
        Ok(())
    }

    /// The step of a timer that goes off in a window. When nothing else happened since the window's
    /// last change, it is a part of that change: a note that saves itself is undone together with
    /// the words that it saved.
    pub fn timer_step(&self, event: &EventRecord, title: &str) -> Step {
        let step = Step::new(event, title, true);
        let latest = self.changes[..self.position].last().filter(|change| {
            change.window_id == event.message.window_id
                && !matches!(change.kind, ChangeKind::WindowClosed { .. })
                && !self.is_in_the_past()
        });
        Step { seq: latest.map_or(step.seq, |change| change.seq), ..step }
    }

    /// Records that `event`, which is part of `step`, changed the app in a window.
    ///
    /// Three kinds of events extend a change that exists already: the result of a command whose
    /// step has a change, a timer (see [`History::timer_step`]), and typing without a pause.
    /// Nothing is recorded for a timer in the past or after a change of another window, nor for
    /// the late result of an undone step. The window's next change starts from there.
    pub fn record_app(
        &mut self,
        store: &mut dyn EventStore,
        event: &EventRecord,
        window_id: &str,
        step: &Step,
        before: AppState,
        after: AppState,
    ) -> Result<(), OsError> {
        let is_ours = |change: &Change| change.window_id == window_id && is_app(&change.kind);
        let previous = self.changes[..self.position].iter().rposition(is_ours);
        let same_step = previous.filter(|index| self.changes[*index].seq == step.seq);
        let same_label = previous.filter(|index| {
            let change = &self.changes[*index];
            (&change.label, &change.actor, &change.run, &change.why)
                == (&step.label, &step.actor, &step.run, &step.why)
        });
        let is_latest = previous.is_some_and(|index| index + 1 == self.position);

        if let Some(index) = same_step {
            // Typing goes on where it stopped only if no more than a pause was between.
            let at_ms = if step.from_timer { self.changes[index].at_ms } else { event.at_ms };
            return self.extend(store, index, (step.seq, at_ms), after);
        }
        let mut undone = self.changes[self.position..].iter();
        if undone.any(|change| change.seq == step.seq) || self.was_taken_back(step.seq) {
            return Ok(());
        }
        if step.from_timer && (previous.is_some() || self.is_in_the_past()) {
            return Ok(());
        }
        let still_typing = |index: &usize| {
            let pause_ends = self.changes[*index].at_ms + TYPING_PAUSE_MS;
            is_typing(&event.message)
                && is_latest
                && !self.is_in_the_past()
                && event.at_ms <= pause_ends
        };
        if let Some(index) = same_label.filter(still_typing) {
            return self.extend(store, index, (step.seq, event.at_ms), after);
        }
        let change = Change {
            seq: step.seq,
            at_ms: event.at_ms,
            actor: step.actor.clone(),
            window_id: window_id.into(),
            label: step.label.clone(),
            why: step.why.clone(),
            run: step.run.clone(),
            kind: ChangeKind::App { before, after },
        };
        self.push(store, change)
    }

    /// Somebody goes on typing in a document: then it is still the latest change, unless they paused or went
    /// somewhere else. Returns whether it is.
    pub fn go_on_typing(
        &mut self,
        store: &mut dyn EventStore,
        next: &Change,
    ) -> Result<bool, OsError> {
        let ChangeKind::Edited { path, steps, file } = &next.kind else { return Ok(false) };
        let ([step], false) = (&steps[..], self.is_in_the_past()) else { return Ok(false) };
        let Some(last) = self.changes.last_mut() else { return Ok(false) };
        let is_same = (&last.actor, &last.window_id, &last.run)
            == (&next.actor, &next.window_id, &next.run)
            && next.at_ms <= last.at_ms + TYPING_PAUSE_MS;
        match &mut last.kind {
            ChangeKind::Edited { path: edited, steps, file: of }
                if is_same && (&*edited, &*of) == (path, file) =>
            {
                let [typed] = &mut steps[..] else { return Ok(false) };
                if !typed.join(step) {
                    return Ok(false);
                }
            }
            _ => return Ok(false),
        }
        (last.seq, last.at_ms) = (next.seq, next.at_ms);
        self.version += 1;
        self.save_from(store, self.changes.len() - 1)?;
        Ok(true)
    }

    /// What a run did becomes one step for undo, except where somebody else did something in between.
    pub fn join_run(&mut self, store: &mut dyn EventStore, run: &str) -> Result<(), OsError> {
        let mut first = None;
        for index in (1..self.position).rev() {
            let is_its = |index: usize| self.changes[index].run.as_deref() == Some(run);
            if is_its(index) && is_its(index - 1) {
                let seq = self.changes[index].seq;
                if self.changes[index - 1].seq != seq {
                    self.changes[index - 1].seq = seq;
                    first = Some(index - 1);
                }
            }
        }
        let Some(first) = first else { return Ok(()) };
        self.version += 1;
        self.save_from(store, first)
    }

    /// Whether a later change took back something of this step.
    fn was_taken_back(&self, seq: u64) -> bool {
        self.changes[..self.position].iter().enumerate().any(|(index, change)| match change.kind {
            ChangeKind::Reverted { ago, .. } => {
                index.checked_sub(ago).is_some_and(|index| self.changes[index].seq == seq)
            }
            _ => false,
        })
    }

    /// Makes the change at `index` end in the state `after`.
    fn extend(
        &mut self,
        store: &mut dyn EventStore,
        index: usize,
        (seq, at_ms): (u64, u64),
        after: AppState,
    ) -> Result<(), OsError> {
        let change = &mut self.changes[index];
        match &mut change.kind {
            ChangeKind::App { after: end, .. } => *end = after,
            ChangeKind::Reverted { change, .. } => {
                if let ChangeKind::App { before: end, .. } = &mut **change {
                    *end = after;
                }
            }
            _ => {}
        }
        (change.seq, change.at_ms) = (seq, at_ms);
        self.version += 1;
        self.save_from(store, index)
    }

    /// Stores the changes from `index` on again.
    fn save_from(&self, store: &mut dyn EventStore, index: usize) -> Result<(), OsError> {
        store.truncate_changes(index)?;
        self.changes[index..].iter().try_for_each(|change| store.push_change(change))
    }
}

/// Whether it is about the model or the code of an app, forward or back.
fn is_app(kind: &ChangeKind) -> bool {
    match kind {
        ChangeKind::App { .. } => true,
        ChangeKind::Reverted { change, .. } => is_app(change),
        _ => false,
    }
}

pub(crate) fn is_typing(message: &Message) -> bool {
    message.text("value").is_some() && message.payload.get("submit").is_none()
}
