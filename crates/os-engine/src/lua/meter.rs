//! Counts the work of one call into Lua, so that no app can keep the OS busy for long. The
//! hook in `sandbox` counts Lua instructions, and `pattern` counts the steps of its search.

use std::cell::Cell;
use std::time::{Duration, Instant};

use mlua::Error;

/// One call into Lua may take this many steps. A normal `view` needs a few thousand.
const MAX_STEPS: u32 = 10_000_000;
/// The backstop for code with few but slow steps, such as copying huge strings.
const MAX_TIME: Duration = Duration::from_secs(1);

/// What the current call has used so far.
#[derive(Default)]
pub struct Meter {
    steps: Cell<u32>,
    /// Nothing is limited while there is no call: moving a model into Lua also triggers the hook.
    call_started: Cell<Option<Instant>>,
    asked_time: Cell<bool>,
}

/// The call has used up its limit. An app can't catch this error: see `sandbox.lua`.
#[derive(Debug, PartialEq)]
pub struct TooLong;

impl Meter {
    pub fn start_call(&self) {
        self.steps.set(0);
        self.call_started.set(Some(Instant::now()));
    }

    /// Lua code asked what time it is.
    pub fn ask_time(&self) {
        self.asked_time.set(true);
    }

    /// Whether that happened since the last look.
    pub fn take_asked_time(&self) -> bool {
        self.asked_time.take()
    }

    pub fn end_call(&self) {
        self.call_started.set(None);
    }

    /// Does something during a call that doesn't count as its time.
    pub fn pause<R>(&self, work: impl FnOnce() -> R) -> R {
        let began = Instant::now();
        let result = work();
        self.call_started.set(self.call_started.get().map(|started| started + began.elapsed()));
        result
    }

    /// Counts work that was done or is about to be done. It doesn't look at the clock, which
    /// would be too slow after every step.
    pub fn spend(&self, steps: usize) -> Result<(), TooLong> {
        let steps = u32::try_from(steps).unwrap_or(u32::MAX);
        self.steps.set(self.steps.get().saturating_add(steps));
        let in_call = self.call_started.get().is_some();
        if in_call && self.steps.get() > MAX_STEPS { Err(TooLong) } else { Ok(()) }
    }

    /// Fails if the steps or the time are used up.
    pub fn check(&self) -> Result<(), TooLong> {
        self.spend(0)?;
        let elapsed = self.call_started.get().map(|started| started.elapsed());
        if elapsed.is_some_and(|time| time > MAX_TIME) { Err(TooLong) } else { Ok(()) }
    }
}

impl From<TooLong> for Error {
    fn from(_: TooLong) -> Error {
        Error::runtime("stopped because it ran too long (is there an endless loop?)")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_calls_are_limited_and_each_starts_at_zero() {
        let meter = Meter::default();
        let limit = MAX_STEPS as usize;
        assert_eq!(meter.spend(limit + 1), Ok(()));
        for _ in 0..2 {
            meter.start_call();
            assert_eq!(meter.spend(limit), Ok(()));
            assert_eq!(meter.spend(1), Err(TooLong));
            assert_eq!(meter.check(), Err(TooLong));
        }
        meter.end_call();
        assert_eq!(meter.check(), Ok(()));
    }
}
