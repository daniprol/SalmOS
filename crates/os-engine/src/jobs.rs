//! Slow work on background threads. Results come back through one channel, which the runtime
//! empties in `tick`.

use std::any::Any;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;
use std::time::Duration;

use os_core::{BouncerDecision, OsError, ToolCall, Usage};

use crate::builds::Report;
use crate::effects::{Latest, Outcome, Request};
use crate::harness::News;
use crate::search::files::{FileHit, FileName};

/// What a job hands to the runtime when it has finished.
pub enum JobResult {
    /// A program shows something new. This and [`JobResult::Progress`] come before the job ends.
    Output { request: Box<Request>, latest: Latest },
    /// A command that an app or an agent asked for.
    Command { request: Box<Request>, result: Result<Outcome, OsError> },
    /// What the large model does while it answers.
    Progress { task_id: String, news: News },
    /// The next tool calls of the large model.
    Answer {
        task_id: String,
        window_id: String,
        answer: Result<Vec<ToolCall>, OsError>,
        usage: Vec<Usage>,
    },
    /// What the small model says about an event in a window.
    Decision { window_id: String, decision: BouncerDecision, usage: Vec<Usage> },
    /// What the checks say about version `version` of a build.
    BuildChecked { build: String, version: u64, report: Report, ticket: Option<u64> },
    /// Whether the agent of this number can be reached.
    Checked { agent: u64, result: Result<(), OsError> },
    /// A key was kept, or forgotten when `is_there` is false.
    Secret { name: String, is_there: bool, result: Result<(), OsError> },
    /// A sign-in at an outside service, or a try of its key, is over. `number` says which one.
    SignedIn { service: String, number: u64, result: Result<(), OsError> },
    /// Everything in the workspace that a search can find.
    Files(Vec<FileName>),
    /// The texts that the search with this number found.
    Lines { number: u64, lines: Vec<FileHit> },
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

    /// Does `work` on a thread of its own. `report` makes the result for the runtime, also when
    /// the work panicked: then it gets the reason, so that nobody waits forever.
    pub fn spawn<T>(
        &mut self,
        work: impl FnOnce() -> T + Send + 'static,
        report: impl FnOnce(Result<T, String>) -> JobResult + Send + 'static,
    ) {
        let (sender, wake) = (self.sender.clone(), self.wake.clone());
        self.pending += 1;
        thread::spawn(move || {
            let result = catch_unwind(AssertUnwindSafe(work));
            let result = report(result.map_err(|panic| crash_report(panic.as_ref())));
            // Fails only when the runtime is gone, and then nobody needs the result.
            let _ = sender.send(result);
            if let Some(wake) = wake {
                wake();
            }
        });
    }

    /// For a job that has something to show before it ends.
    pub fn reporter(&self) -> impl Fn(JobResult) + Send + 'static {
        let (sender, wake) = (self.sender.clone(), self.wake.clone());
        move |result| {
            let _ = sender.send(result);
            if let Some(wake) = &wake {
                wake();
            }
        }
    }

    /// How many jobs have not been collected yet.
    pub fn pending(&self) -> usize {
        self.pending
    }

    /// A finished job, or something that a job shows, if there is one. Never waits.
    pub fn finished(&mut self) -> Option<JobResult> {
        let result = self.receiver.try_recv().ok()?;
        Some(self.count(result))
    }

    fn count(&mut self, result: JobResult) -> JobResult {
        if !matches!(result, JobResult::Output { .. } | JobResult::Progress { .. }) {
            self.pending -= 1;
        }
        result
    }

    /// Blocks until a job finishes or shows something. `None` when that takes longer than `timeout`.
    pub fn wait(&mut self, timeout: Duration) -> Option<JobResult> {
        let result = self.receiver.recv_timeout(timeout).ok()?;
        Some(self.count(result))
    }
}

fn crash_report(panic: &(dyn Any + Send)) -> String {
    let text = panic.downcast_ref::<String>().map(String::as_str);
    let text = text.or_else(|| panic.downcast_ref::<&str>().copied());
    format!("it crashed: {}", text.unwrap_or("nobody knows why"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_job_calls_the_waker_after_its_result_arrived() {
        let mut jobs = Jobs::default();
        let (woke, waiting) = channel();
        jobs.set_wake(Arc::new(move || woke.send(()).unwrap()));
        jobs.spawn(
            || Ok(Vec::new()),
            |answer| JobResult::Answer {
                task_id: "task".into(),
                window_id: "desktop".into(),
                answer: answer.unwrap_or_else(|panic| Err(OsError::Brain(panic))),
                usage: Vec::new(),
            },
        );
        waiting.recv().unwrap();
        assert!(jobs.finished().is_some());
    }
}
