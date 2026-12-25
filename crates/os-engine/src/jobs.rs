//! Slow work on background threads. Results come back through one channel, which the runtime
//! empties in `tick`.

use std::any::Any;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;
use std::time::Duration;

use os_core::{BouncerDecision, OsError, ToolCall};

use crate::effects::{Outcome, Request};

/// What a finished job hands to the runtime.
pub enum JobResult {
    /// A command that an app or an agent asked for.
    Command { request: Box<Request>, result: Result<Outcome, OsError> },
    /// The next tool calls of the large model.
    Answer { task_id: String, answer: Result<Vec<ToolCall>, OsError> },
    /// What the small model says about an event in a window.
    Decision { window_id: String, decision: BouncerDecision },
}

pub struct Jobs {
    sender: Sender<JobResult>,
    receiver: Receiver<JobResult>,
    pending: usize,
}

impl Default for Jobs {
    fn default() -> Self {
        let (sender, receiver) = channel();
        Jobs { sender, receiver, pending: 0 }
    }
}

impl Jobs {
    /// Does `work` on a thread of its own. `report` makes the result for the runtime, also when
    /// the work panicked: then it gets the reason, so that nobody waits forever.
    pub fn spawn<T>(
        &mut self,
        work: impl FnOnce() -> T + Send + 'static,
        report: impl FnOnce(Result<T, String>) -> JobResult + Send + 'static,
    ) {
        let sender = self.sender.clone();
        self.pending += 1;
        thread::spawn(move || {
            let result = catch_unwind(AssertUnwindSafe(work));
            let result = report(result.map_err(|panic| crash_report(panic.as_ref())));
            // Fails only when the runtime is gone, and then nobody needs the result.
            let _ = sender.send(result);
        });
    }

    /// How many jobs have not been collected yet.
    pub fn pending(&self) -> usize {
        self.pending
    }

    /// A finished job, if there is one. Never waits.
    pub fn finished(&mut self) -> Option<JobResult> {
        let result = self.receiver.try_recv().ok()?;
        self.pending -= 1;
        Some(result)
    }

    /// Blocks until a job finishes. `None` when that takes longer than `timeout`.
    pub fn wait(&mut self, timeout: Duration) -> Option<JobResult> {
        let result = self.receiver.recv_timeout(timeout).ok()?;
        self.pending -= 1;
        Some(result)
    }
}

fn crash_report(panic: &(dyn Any + Send)) -> String {
    let text = panic.downcast_ref::<String>().map(String::as_str);
    let text = text.or_else(|| panic.downcast_ref::<&str>().copied());
    format!("it crashed: {}", text.unwrap_or("nobody knows why"))
}
