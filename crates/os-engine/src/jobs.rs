//! Slow work on background threads. Results come back through one channel, which the runtime
//! empties in `tick`.

use std::sync::Arc;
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

/// Called on the thread of a job when its result is ready.
pub type Wake = Arc<dyn Fn() + Send + Sync>;

pub struct Jobs {
    sender: Sender<JobResult>,
    receiver: Receiver<JobResult>,
    pending: usize,
    wake: Option<Wake>,
}

impl Default for Jobs {
    fn default() -> Self {
        let (sender, receiver) = channel();
        Jobs { sender, receiver, pending: 0, wake: None }
    }
}

impl Jobs {
    pub fn set_wake(&mut self, wake: Wake) {
        self.wake = Some(wake);
    }

    pub fn spawn(&mut self, job: impl FnOnce() -> JobResult + Send + 'static) {
        let (sender, wake) = (self.sender.clone(), self.wake.clone());
        self.pending += 1;
        thread::spawn(move || {
            // Fails only when the runtime is gone, and then nobody needs the result.
            let _ = sender.send(job());
            if let Some(wake) = wake {
                wake();
            }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_job_calls_the_waker_after_its_result_arrived() {
        let mut jobs = Jobs::default();
        let (woke, waiting) = channel();
        jobs.set_wake(Arc::new(move || woke.send(()).unwrap()));
        jobs.spawn(|| JobResult::Answer { task_id: "task".into(), answer: Ok(Vec::new()) });
        waiting.recv().unwrap();
        assert!(jobs.finished().is_some());
    }
}
