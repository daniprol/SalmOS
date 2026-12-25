//! Undo, redo and time travel.
//!
//! The history is one line of changes for the whole desktop, with a position: the changes
//! before it are in effect, the ones after it were undone and can be redone until something
//! new happens.

use os_core::{Actor, AppState, Change, ChangeKind, EventRecord, EventStore, Message, OsError};

use crate::effects::Request;
use crate::runtime::Runtime;

/// Keystrokes that are closer together than this are one change.
pub(crate) const TYPING_PAUSE_MS: u64 = 1500;

/// One thing that somebody did, with everything that came from it. A click that opens a file is
/// one step, although the text arrives later in a message of its own.
#[derive(Debug, Clone, PartialEq)]
pub struct Step {
    /// The event that started it.
    pub seq: u64,
    pub label: String,
    /// A timer did it. Ticks of the same timer count as one change.
    pub from_timer: bool,
}

impl Step {
    pub fn new(event: &EventRecord, from_timer: bool) -> Self {
        Step { seq: event.seq, label: app_label(&event.message), from_timer }
    }
}

pub struct History {
    changes: Vec<Change>,
    position: usize,
}

impl History {
    pub fn load(store: &dyn EventStore, position: Option<usize>) -> Result<Self, OsError> {
        let changes = store.changes()?;
        let position = position.unwrap_or(changes.len()).min(changes.len());
        Ok(History { changes, position })
    }

    /// How many changes are in effect.
    pub fn position(&self) -> usize {
        self.position
    }

    /// `(seq, description)` of every change, oldest first.
    pub fn labels(&self) -> Vec<(u64, String)> {
        self.changes.iter().map(|change| (change.seq, change.label.clone())).collect()
    }

    /// Adds a change. Whatever was undone can't be redone after this.
    pub fn push(&mut self, store: &mut dyn EventStore, change: Change) -> Result<(), OsError> {
        if self.position < self.changes.len() {
            store.truncate_changes(self.position)?;
            self.changes.truncate(self.position);
        }
        store.push_change(&change)?;
        self.changes.push(change);
        self.position += 1;
        Ok(())
    }

    /// Records that `event`, which is part of `step`, changed an app.
    ///
    /// Three kinds of events extend a change that exists already: typing without a pause, the
    /// next tick of a timer, and the result of a command whose step has a change. If another
    /// window changed in between, the last two are not recorded at all. Nothing is lost by
    /// that, because the window's next change starts from there.
    pub fn record_app(
        &mut self,
        store: &mut dyn EventStore,
        event: &EventRecord,
        step: &Step,
        before: AppState,
        after: AppState,
    ) -> Result<(), OsError> {
        let window_id = &event.message.window_id;
        let is_ours = |change: &Change| {
            change.window_id == *window_id && matches!(change.kind, ChangeKind::App { .. })
        };
        let previous = self.changes[..self.position].iter().rfind(|change| is_ours(change));
        let repeats = previous.is_some_and(|change| change.label == step.label);
        let same_step = self.changes.iter().any(|change| change.seq == step.seq && is_ours(change));

        let latest = self.position.checked_sub(1).map(|index| &self.changes[index]);
        let latest = latest.filter(|change| is_ours(change) && change.label == step.label);
        if same_step || (step.from_timer && repeats) {
            return match latest {
                Some(_) => self.extend_latest(store, event, step.seq, after),
                None => Ok(()),
            };
        }
        let keeps_typing = is_typing(&event.message)
            && self.position == self.changes.len()
            && latest.is_some_and(|change| event.at_ms <= change.at_ms + TYPING_PAUSE_MS);
        if keeps_typing {
            return self.extend_latest(store, event, step.seq, after);
        }
        let change = Change {
            seq: step.seq,
            at_ms: event.at_ms,
            window_id: window_id.clone(),
            label: step.label.clone(),
            kind: ChangeKind::App { before, after },
        };
        self.push(store, change)
    }

    /// Makes the latest change in effect end in the state `after`.
    fn extend_latest(
        &mut self,
        store: &mut dyn EventStore,
        event: &EventRecord,
        seq: u64,
        after: AppState,
    ) -> Result<(), OsError> {
        let latest = self.position - 1;
        let change = &mut self.changes[latest];
        if let ChangeKind::App { after: end, .. } = &mut change.kind {
            *end = after;
        }
        (change.seq, change.at_ms) = (seq, event.at_ms);
        store.truncate_changes(latest)?;
        self.changes[latest..].iter().try_for_each(|change| store.push_change(change))
    }
}

/// What a person reads in the history, such as `todo: delete 3`. Anybody but the
/// person at this computer is named: `notes: patch (agent:salmos)`.
fn app_label(message: &Message) -> String {
    let mut label = format!("{}: {}", message.window_id, message.msg_type);
    if let Some(arg) = message.text("arg") {
        label = format!("{label} {arg}");
    }
    if message.payload.get("submit").is_some() {
        label.push_str(" (enter)");
    }
    if message.actor != Actor::Human {
        label = format!("{label} ({})", message.actor);
    }
    label
}

pub(crate) fn is_typing(message: &Message) -> bool {
    message.text("value").is_some() && message.payload.get("submit").is_none()
}

/// The ways to move through the history.
#[derive(Clone, Copy, PartialEq)]
enum Direction {
    Back,
    Forward,
}

impl Runtime {
    pub(crate) fn undo(&mut self) -> Result<(), OsError> {
        self.move_one_step(Direction::Back)
    }

    pub(crate) fn redo(&mut self) -> Result<(), OsError> {
        self.move_one_step(Direction::Forward)
    }

    /// Goes to the moment when the first `position` changes were in effect. Keeps going when a
    /// change fails, and returns the first error.
    pub(crate) fn travel(&mut self, position: usize) -> Result<(), OsError> {
        if position > self.history.changes.len() {
            return Err(OsError::Invalid(format!("the history has no position {position}")));
        }
        let mut result = Ok(());
        while self.history.position != position {
            let back = self.history.position > position;
            let direction = if back { Direction::Back } else { Direction::Forward };
            result = result.and(self.apply_next(direction).map(drop));
        }
        self.announce_changed_files();
        result
    }

    /// One press of undo or redo: every change of one step. Passes over the changes of windows
    /// that were closed, because a person would see nothing happen.
    fn move_one_step(&mut self, direction: Direction) -> Result<(), OsError> {
        let Some(mut seq) = self.next_seq(direction) else {
            let name = if direction == Direction::Back { "undo" } else { "redo" };
            return Err(OsError::Invalid(format!("there is nothing to {name}")));
        };
        let mut result = Ok(());
        let mut something_changed = false;
        while let Some(next) = self.next_seq(direction) {
            if something_changed && next != seq {
                break;
            }
            seq = next;
            match self.apply_next(direction) {
                Ok(changed) => something_changed |= changed,
                Err(error) => {
                    something_changed = true;
                    result = result.and(Err(error));
                }
            }
        }
        self.announce_changed_files();
        result
    }

    /// The step that the next change in this direction belongs to.
    fn next_seq(&self, direction: Direction) -> Option<u64> {
        let index = match direction {
            Direction::Back => self.history.position.checked_sub(1)?,
            Direction::Forward => self.history.position,
        };
        Some(self.history.changes.get(index)?.seq)
    }

    /// Moves over one change and applies it. Returns false when its window is gone. The
    /// position also moves when the change fails, so that one lost file can't block the rest.
    fn apply_next(&mut self, direction: Direction) -> Result<bool, OsError> {
        let back = direction == Direction::Back;
        let index = if back { self.history.position - 1 } else { self.history.position };
        self.history.position = if back { index } else { index + 1 };

        let change = &self.history.changes[index];
        let ChangeKind::App { before, after } = &change.kind else {
            return self.workspace.apply(&change.kind, back).map(|()| true);
        };
        let (window_id, state) = (change.window_id.clone(), if back { before } else { after });
        let state = state.clone();
        let Ok(app) = self.app_mut(&window_id) else { return Ok(false) };
        app.restore(&state)?;
        self.set_hint(&window_id, None);
        Ok(true)
    }

    pub(crate) fn record_file_change(
        &mut self,
        request: &Request,
        kind: ChangeKind,
    ) -> Result<(), OsError> {
        let action = match &kind {
            ChangeKind::FileWritten { path, .. } => format!("write {path}"),
            ChangeKind::FileTrashed { path, .. } => format!("delete {path}"),
            ChangeKind::App { .. } => "change".into(),
        };
        let change = Change {
            seq: request.step.as_ref().map_or(0, |step| step.seq),
            at_ms: (self.clock)(),
            window_id: request.window_id.clone(),
            label: format!("{}: {action}", request.acting_as()),
            kind,
        };
        self.history.push(self.store.as_mut(), change)
    }
}

#[cfg(test)]
mod tests {
    use os_core::{Actor, InMemoryEventStore};
    use serde_json::{Value, json};

    use super::*;

    /// Records changes to one number per window, the way the runtime does.
    struct Recorder {
        store: InMemoryEventStore,
        history: History,
    }

    impl Recorder {
        fn new() -> Self {
            let store = InMemoryEventStore::default();
            let history = History::load(&store, None).unwrap();
            Recorder { store, history }
        }

        /// Something happened at `at_ms` that made the app's number `model`.
        fn record(&mut self, message: &Message, at_ms: u64, from_timer: bool, model: i32) -> Step {
            let step = Step::new(&self.event(message, at_ms), from_timer);
            self.record_result(&step, message, at_ms, model);
            step
        }

        fn record_result(&mut self, step: &Step, message: &Message, at_ms: u64, model: i32) {
            let event = self.event(message, at_ms);
            let state = |model: i32| AppState { model: json!(model), patches: vec![] };
            self.history
                .record_app(&mut self.store, &event, step, state(model - 1), state(model))
                .unwrap();
        }

        fn event(&self, message: &Message, at_ms: u64) -> EventRecord {
            EventRecord { seq: at_ms, at_ms, message: message.clone() }
        }

        /// `(label, model after)` of every change. The store must agree.
        fn entries(&self) -> Vec<(String, Value)> {
            assert_eq!(self.store.changes().unwrap(), self.history.changes);
            let entry = |change: &Change| match &change.kind {
                ChangeKind::App { after, .. } => (change.label.clone(), after.model.clone()),
                _ => unreachable!(),
            };
            self.history.changes.iter().map(entry).collect()
        }
    }

    fn message(actor: Actor, window_id: &str, msg_type: &str) -> Message {
        Message::new(actor, window_id, msg_type, json!({}))
    }

    fn typing(msg_type: &str) -> Message {
        Message::new(Actor::Human, "notes", msg_type, json!({ "value": "text" }))
    }

    #[test]
    fn typing_without_a_pause_is_one_change() {
        let mut recorder = Recorder::new();
        recorder.record(&typing("body"), 1000, false, 1);
        recorder.record(&typing("body"), 2000, false, 2);
        recorder.record(&typing("body"), 3000, false, 3);
        assert_eq!(recorder.entries(), [("notes: body".to_string(), json!(3))]);

        recorder.record(&typing("body"), 9000, false, 4);
        recorder.record(&typing("title"), 9001, false, 5);
        assert_eq!(recorder.entries().len(), 3);
    }

    #[test]
    fn a_result_belongs_to_the_step_that_asked_for_it() {
        let mut recorder = Recorder::new();
        let result = message(Actor::System, "files", "file_read");
        let step = recorder.record(&message(Actor::Human, "files", "open"), 1, false, 1);
        recorder.record_result(&step, &result, 2, 2);
        assert_eq!(recorder.entries(), [("files: open".to_string(), json!(2))]);

        let click = recorder.event(&message(Actor::Human, "files", "reload"), 3);
        recorder.record_result(&Step::new(&click, false), &result, 4, 3);
        let expected = [("files: open", 2), ("files: reload", 3)];
        assert_eq!(recorder.entries(), expected.map(|(l, model)| (l.to_string(), json!(model))));
    }

    #[test]
    fn a_clock_does_not_fill_the_history_or_block_redo() {
        let mut recorder = Recorder::new();
        let tick = message(Actor::Human, "clock", "tick");
        recorder.record(&tick, 1000, true, 1);
        recorder.record(&tick, 2000, true, 2);
        recorder.record(&message(Actor::Human, "notes", "save"), 2500, false, 1);
        recorder.record(&tick, 3000, true, 3);
        let expected = |ticks: i32| {
            [("clock: tick".to_string(), json!(ticks)), ("notes: save".to_string(), json!(1))]
        };
        assert_eq!(recorder.entries(), expected(2));

        recorder.history.position = 1;
        recorder.record(&tick, 4000, true, 4);
        assert_eq!(recorder.entries(), expected(4));
    }
}
