//! An event store that keeps everything in memory, for tests and demos.

use std::collections::BTreeMap;

use serde_json::Value;

use crate::error::OsError;
use crate::event::{EventRecord, Message};
use crate::history::{Change, JournalStep, Timer};
use crate::ports::EventStore;
use crate::run::Run;
use crate::usage::LlmCall;

/// An [`EventStore`] that forgets everything when the program ends. For tests and demos.
#[derive(Debug, Default)]
pub struct InMemoryEventStore {
    events: Vec<EventRecord>,
    changes: Vec<Change>,
    steps: BTreeMap<(String, u32), JournalStep>,
    runs: Vec<Run>,
    timers: Vec<Timer>,
    next_timer_id: u64,
    llm_calls: Vec<LlmCall>,
    values: BTreeMap<String, Value>,
}

impl EventStore for InMemoryEventStore {
    fn append(&mut self, at_ms: u64, message: &Message) -> Result<EventRecord, OsError> {
        let seq = self.events.last().map_or(0, |event| event.seq) + 1;
        let record = EventRecord { seq, at_ms, message: message.clone() };
        self.events.push(record.clone());
        Ok(record)
    }

    fn events_since(&self, seq: u64) -> Result<Vec<EventRecord>, OsError> {
        Ok(self.events.iter().filter(|event| event.seq > seq).cloned().collect())
    }

    fn keep_events(&mut self, count: usize) -> Result<(), OsError> {
        self.events.drain(..self.events.len().saturating_sub(count));
        Ok(())
    }

    fn push_change(&mut self, change: &Change) -> Result<(), OsError> {
        self.changes.push(change.clone());
        Ok(())
    }

    fn truncate_changes(&mut self, len: usize) -> Result<(), OsError> {
        self.changes.truncate(len);
        Ok(())
    }

    fn drop_oldest_changes(&mut self, count: usize) -> Result<(), OsError> {
        self.changes.drain(..count.min(self.changes.len()));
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

    fn put_run(&mut self, run: &Run) -> Result<(), OsError> {
        match self.runs.iter_mut().find(|old| old.id == run.id) {
            Some(old) => *old = run.clone(),
            None => self.runs.push(run.clone()),
        }
        Ok(())
    }

    fn runs(&self) -> Result<Vec<Run>, OsError> {
        Ok(self.runs.clone())
    }

    fn remove_run(&mut self, id: &str) -> Result<(), OsError> {
        self.runs.retain(|run| run.id != id);
        self.steps.retain(|(task_id, _), _| task_id != id);
        Ok(())
    }

    fn add_timer(&mut self, due_ms: u64, message: &Message) -> Result<Timer, OsError> {
        self.next_timer_id += 1;
        let timer = Timer { id: self.next_timer_id, due_ms, message: message.clone() };
        self.timers.push(timer.clone());
        Ok(timer)
    }

    fn take_due_timers(&mut self, now_ms: u64, max: usize) -> Result<Vec<Timer>, OsError> {
        self.timers.sort_by_key(|timer| (timer.due_ms, timer.id));
        let due = self.timers.iter().take_while(|timer| timer.due_ms <= now_ms).count();
        Ok(self.timers.drain(..due.min(max)).collect())
    }

    fn next_timer_ms(&self) -> Result<Option<u64>, OsError> {
        Ok(self.timers.iter().map(|timer| timer.due_ms).min())
    }

    fn timers_of(&self, window_id: &str) -> Result<Vec<Timer>, OsError> {
        let is_ours = |timer: &&Timer| timer.message.window_id == window_id;
        Ok(self.timers.iter().filter(is_ours).cloned().collect())
    }

    fn remove_timers_of(&mut self, window_id: &str) -> Result<(), OsError> {
        self.timers.retain(|timer| timer.message.window_id != window_id);
        Ok(())
    }

    fn add_llm_call(&mut self, call: &LlmCall) -> Result<(), OsError> {
        self.llm_calls.push(call.clone());
        Ok(())
    }

    fn llm_calls_since(&self, at_ms: u64) -> Result<Vec<LlmCall>, OsError> {
        Ok(self.llm_calls.iter().filter(|call| call.at_ms >= at_ms).cloned().collect())
    }

    fn set_value(&mut self, key: &str, value: &Value) -> Result<(), OsError> {
        self.values.insert(key.to_string(), value.clone());
        Ok(())
    }

    fn value(&self, key: &str) -> Result<Option<Value>, OsError> {
        Ok(self.values.get(key).cloned())
    }
}
