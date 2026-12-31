//! Slow work on background threads. Results come back through one channel, which the runtime
//! empties in `tick`.
//!
//! A program in a web page has no threads. There a job waits until the runtime looks for results, and
//! runs then.

use std::collections::VecDeque;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, OnceLock};
#[cfg(not(target_family = "wasm"))]
use std::thread;
use std::time::Duration;

use os_core::document::results::Results;
use os_core::language::{speak, spoken};
use os_core::{
    CallerNews, Check, FoundServer, Heard, Idea, Language, OsError, QuickAnswer, SignInPage, ToolCall,
    Transport, Usage,
};
use serde_json::Value;

use crate::branches::{Compared, Made};
use crate::builds::Report;
use crate::builds::checks::rehearsal::Tried;
use crate::documents::{AskedRow, FoundPictures, ReadFile, WrittenFile};
use crate::effects::{Brought, Latest, Outcome, Request};
use crate::harness::{AppChange, Found, News};
use crate::people::PeopleNews;
use crate::search::files::{FileHit, FileName};
use crate::taking::Arrival;
use crate::wall::{crashed, guard};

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
    /// How a job goes on that the person began by hand.
    WentOn {
        task_id: String,
        window_id: String,
        answer: Result<QuickAnswer, OsError>,
        /// The rows that it is about, when it fills cells.
        asked: Vec<AskedRow>,
        usage: Vec<Usage>,
    },
    /// What there is to add to a window, for each file.
    Found { task_id: String, window_id: String, found: Vec<Found>, usage: Vec<Usage> },
    /// The ideas for a window. `number` says which question this answers.
    Ideas { number: u64, window_id: String, ideas: Result<Vec<Idea>, OsError>, usage: Vec<Usage> },
    /// The small model looked at a letter for a window, and maybe it could not.
    LetterRead { agent: u64, window_id: String, problem: Option<OsError>, usage: Vec<Usage> },
    /// What the checks say about version `version` of a build.
    BuildChecked { build: String, version: u64, report: Report, ticket: Option<u64> },
    /// What happened when a change of an app was tried in a copy.
    AppTried {
        ticket: u64,
        code: Vec<String>,
        change: Box<AppChange>,
        tried: Result<Tried, String>,
    },
    /// The copy for a run is ready, or can't be made.
    BranchMade { branch: String, ticket: u64, result: Result<Made, OsError> },
    /// What the agents changed in a copy.
    BranchCompared { branch: String, result: Result<Compared, OsError> },
    /// The files that the person dropped or pasted are in the workspace.
    Brought { arrival: Box<Arrival>, result: Result<Vec<Brought>, OsError> },
    /// Nobody needed it any more.
    Deleted,
    /// Whether the agent of this number can be reached.
    Checked { agent: u64, result: Result<(), OsError> },
    /// The way to somebody else's desktop is there, or not. `number` says for which window.
    Joined { number: u64, result: Result<Box<dyn Transport>, OsError> },
    /// An agent outside of SalmOS wants something, or is gone.
    Caller(CallerNews),
    /// A key was kept, or forgotten when `is_there` is false.
    Secret { name: String, is_there: bool, result: Result<(), OsError> },
    /// The person can sign in at this page now. It comes before [`JobResult::SignedIn`].
    SignInOpened { service: String, number: u64, page: SignInPage },
    /// A sign-in at an outside service, or a try of its key, is over. `number` says which one.
    SignedIn { service: String, number: u64, result: Result<(), OsError> },
    /// The person added servers, or could not. `connect` when they want to use the new one at once.
    ServersAdded { result: Result<Vec<String>, OsError>, connect: bool },
    /// What the public list of servers has for some words.
    ServersFound { words: String, result: Result<Vec<FoundServer>, OsError> },
    /// Something that nobody waits for happened outside, such as a new mail. Every window of the app
    /// gets it as the message `news`, which is not stored.
    News { app: &'static str, payload: Value },
    /// Something about other people, see [`crate::people`].
    People(PeopleNews),
    /// The newest versions of saved apps, by their ids.
    Versions(Vec<(String, String)>),
    /// The apps that SalmOS checked. `None` when the server can't be reached.
    Checks { server: String, list: Option<Vec<Check>> },
    /// The lines of a file that is no text.
    DocumentRead(Box<ReadFile>),
    /// What will be in such a file after it is saved.
    DocumentWritten(Box<WrittenFile>),
    /// The pictures of such a file.
    PicturesFound(FoundPictures),
    /// Everything in the workspace that a search can find.
    Files(Vec<FileName>),
    /// What the formulas in a version of a document show.
    Calculated { path: String, version: u64, result: Result<Results, OsError> },
    /// The words of a language that were looked up, and which of them are wrong.
    WordsChecked { language: Language, result: Result<(Vec<String>, Vec<String>), OsError> },
    /// What somebody could have meant with a wrong word.
    Suggested { language: Language, word: String, suggestions: Vec<String> },
    /// The texts that the search with this number found.
    Lines { number: u64, lines: Vec<FileHit> },
}

/// Called on the thread of a job when its result is ready.
pub type Wake = Arc<dyn Fn() + Send + Sync>;

type Job = Box<dyn FnOnce() + Send>;

pub struct Jobs {
    sender: Sender<JobResult>,
    receiver: Receiver<JobResult>,
    pending: usize,
    /// Set later than some reporters are made, and they need it too.
    wake: Arc<OnceLock<Wake>>,
    /// The jobs that no thread does, oldest first. Only in a web page.
    waiting: VecDeque<Job>,
}

impl Default for Jobs {
    fn default() -> Self {
        let (sender, receiver) = channel();
        Jobs { sender, receiver, pending: 0, wake: Arc::default(), waiting: VecDeque::new() }
    }
}

impl Jobs {
    /// Only the first one counts.
    pub fn set_wake(&mut self, wake: Wake) {
        let _ = self.wake.set(wake);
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
        let language = spoken();
        self.begin(Box::new(move || {
            speak(language);
            let result = report(guard(work).map_err(|reason| crashed(&reason)));
            // Fails only when the runtime is gone, and then nobody needs the result.
            let _ = sender.send(result);
            if let Some(wake) = wake.get() {
                wake();
            }
        }));
    }

    #[cfg(not(target_family = "wasm"))]
    fn begin(&mut self, job: Job) {
        thread::spawn(job);
    }

    #[cfg(target_family = "wasm")]
    fn begin(&mut self, job: Job) {
        self.waiting.push_back(job);
    }

    /// Does a job that waits, unless there are results already.
    fn next_result(&mut self) -> Option<JobResult> {
        loop {
            if let Ok(result) = self.receiver.try_recv() {
                return Some(result);
            }
            self.waiting.pop_front()?();
        }
    }

    /// For a job that has something to show before it ends.
    pub fn reporter(&self) -> impl Fn(JobResult) + Send + Sync + 'static {
        let (sender, wake) = (self.sender.clone(), self.wake.clone());
        move |result| {
            let _ = sender.send(result);
            if let Some(wake) = wake.get() {
                wake();
            }
        }
    }

    /// Wakes the program that sleeps, for something that is no job.
    pub fn waker(&self) -> Heard {
        let wake = self.wake.clone();
        Box::new(move || {
            if let Some(wake) = wake.get() {
                wake();
            }
        })
    }

    /// How many jobs have not been collected yet.
    pub fn pending(&self) -> usize {
        self.pending
    }

    /// A finished job, or something that a job shows, if there is one. Never waits for a thread.
    pub fn finished(&mut self) -> Option<JobResult> {
        let result = self.next_result()?;
        Some(self.count(result))
    }

    fn count(&mut self, result: JobResult) -> JobResult {
        let is_ahead = matches!(
            result,
            JobResult::Output { .. } | JobResult::Progress { .. } | JobResult::SignInOpened { .. }
        );
        let is_no_job = matches!(
            result,
            JobResult::News { .. } | JobResult::LetterRead { .. } | JobResult::Caller(_)
        );
        if !is_ahead && !is_no_job {
            self.pending -= 1;
        }
        result
    }

    /// Blocks until a job finishes or shows something. `None` when that takes longer than `timeout`.
    pub fn wait(&mut self, timeout: Duration) -> Option<JobResult> {
        let result = self.next_result().or_else(|| self.receiver.recv_timeout(timeout).ok())?;
        Some(self.count(result))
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

    #[test]
    fn a_job_without_a_thread_runs_when_somebody_wants_its_result() {
        let mut jobs = Jobs { pending: 2, ..Jobs::default() };
        for _ in 0..2 {
            let sender = jobs.sender.clone();
            let work = move || sender.send(JobResult::Files(Vec::new())).unwrap();
            jobs.waiting.push_back(Box::new(work));
        }
        assert!(jobs.finished().is_some());
        assert_eq!((jobs.pending(), jobs.waiting.len()), (1, 1), "one after the other");
        assert!(jobs.wait(Duration::ZERO).is_some());
        assert!(jobs.finished().is_none());
    }
}
