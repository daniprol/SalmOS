//! The event bus: every message goes on it before anything happens, and stays in the store.

use os_core::{EventRecord, Message, OsError};
use serde_json::Value;

use super::Runtime;

/// How many events the store keeps. Each can hold a whole text, so older ones are forgotten at
/// every start and after `FORGET_EVERY` new ones.
pub(super) const KEPT_EVENTS: usize = 2000;
const FORGET_EVERY: u64 = 500;
/// How many events system apps such as the history can see.
pub(crate) const RECENT_EVENTS: usize = 100;

impl Runtime {
    /// The latest events, oldest first.
    pub fn events(&self) -> impl Iterator<Item = &EventRecord> {
        self.events.iter()
    }

    /// Puts a message on the event bus.
    pub(crate) fn log(&mut self, message: Message) -> Result<EventRecord, OsError> {
        let event = self.store.append((self.clock)(), &message)?;
        self.events.push_back(event.clone());
        if self.events.len() > RECENT_EVENTS {
            self.events.pop_front();
        }
        if event.seq % FORGET_EVERY == 0 {
            self.store.keep_events(KEPT_EVENTS)?;
        }
        self.version += 1;
        Ok(event)
    }

    /// The same for a message that may be for a private app: that there was one, but not what it said. The
    /// answer still has everything, for the app.
    pub(super) fn log_without_words(&mut self, message: Message) -> Result<EventRecord, OsError> {
        let Message { actor, window_id, msg_type, payload } = &message;
        let Some((msg_type, payload)) = self.without_words(actor, window_id, msg_type, payload)
        else {
            return self.log(message);
        };
        let event = self.log(Message { msg_type, payload, ..message.clone() })?;
        Ok(EventRecord { message, ..event })
    }

    /// A message that is not worth remembering.
    pub(super) fn unlogged(&mut self, message: Message) -> EventRecord {
        self.version += 1;
        EventRecord { seq: self.last_seq(), at_ms: (self.clock)(), message }
    }

    pub(crate) fn last_seq(&self) -> u64 {
        self.events.back().map_or(0, |event| event.seq)
    }
}

/// Takes the pixels out of a picture. The app gets them, but the event bus only remembers that
/// there was a picture: it would soon hold nothing else.
pub(super) fn take_pixels(message: &mut Message) -> Option<Value> {
    message.payload.pointer_mut("/picture/pixels").map(Value::take)
}
