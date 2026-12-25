use std::collections::BTreeMap;

use serde_json::Value;

use crate::error::OsError;
use crate::event::{EventRecord, Message};
use crate::history::{Change, JournalStep, Timer};
use crate::ports::EventStore;

/// An [`EventStore`] that forgets everything when the program ends. For tests and demos.
#[derive(Debug, Default)]
pub struct InMemoryEventStore {
    events: Vec<EventRecord>,
    changes: Vec<Change>,
    steps: BTreeMap<(String, u32), JournalStep>,
    timers: Vec<Timer>,
    next_timer_id: u64,
    values: BTreeMap<String, Value>,
}

impl EventStore for InMemoryEventStore {
    fn append(&mut self, at_ms: u64, message: &Message) -> Result<EventRecord, OsError> {
        let seq = self.events.len() as u64 + 1;
        let record = EventRecord { seq, at_ms, message: message.clone() };
        self.events.push(record.clone());
        Ok(record)
    }

    fn events_since(&self, seq: u64) -> Result<Vec<EventRecord>, OsError> {
        Ok(self.events.iter().filter(|event| event.seq > seq).cloned().collect())
    }

    fn push_change(&mut self, change: &Change) -> Result<(), OsError> {
        self.changes.push(change.clone());
        Ok(())
    }

    fn truncate_changes(&mut self, len: usize) -> Result<(), OsError> {
        self.changes.truncate(len);
        Ok(())
    }

    fn changes(&self) -> Result<Vec<Change>, OsError> {
        Ok(self.changes.clone())
    }

    fn put_step(&mut self, step: &JournalStep) -> Result<(), OsError> {
        self.steps.insert((step.task_id.clone(), step.step), step.clone());
        Ok(())
    }

    fn steps(&self, task_id: &str) -> Result<Vec<JournalStep>, OsError> {
        Ok(self.steps.values().filter(|step| step.task_id == task_id).cloned().collect())
    }

    fn unfinished_steps(&self) -> Result<Vec<JournalStep>, OsError> {
        Ok(self.steps.values().filter(|step| step.result.is_none()).cloned().collect())
    }

    fn add_timer(&mut self, due_ms: u64, message: &Message) -> Result<Timer, OsError> {
        self.next_timer_id += 1;
        let timer = Timer { id: self.next_timer_id, due_ms, message: message.clone() };
        self.timers.push(timer.clone());
        Ok(timer)
    }

    fn take_due_timers(&mut self, now_ms: u64) -> Result<Vec<Timer>, OsError> {
        let (mut due, waiting): (Vec<_>, Vec<_>) =
            self.timers.drain(..).partition(|timer| timer.due_ms <= now_ms);
        self.timers = waiting;
        due.sort_by_key(|timer| (timer.due_ms, timer.id));
        Ok(due)
    }

    fn set_value(&mut self, key: &str, value: &Value) -> Result<(), OsError> {
        self.values.insert(key.to_string(), value.clone());
        Ok(())
    }

    fn value(&self, key: &str) -> Result<Option<Value>, OsError> {
        Ok(self.values.get(key).cloned())
    }
}
