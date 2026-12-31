//! The agent's side: a run gets a copy, works there, and at the end the copy is compared with the
//! person's files. A helper works on the copy of the run that it helps.
//!
//! Without a copy nothing here falls back to the person's files: they asked for a copy to keep them safe.

use os_core::{
    Attempt, Branch, BranchChanges, BranchState, OsError, Run, ToolCall, ToolResult, tr,
};
use serde_json::json;

use super::compare::Comparison;
use super::list::Entry;
use super::on_copy::brief;
use super::{Made, folder, settling};
use crate::builds::build_of;
use crate::effects::{Request, Workspace};
use crate::harness::Ran;
use crate::jobs::JobResult;
use crate::runtime::Runtime;

/// How often SalmOS tries to move a copy away.
const TRIES: usize = 3;

/// What a comparison at the end of a run says.
pub struct Compared {
    changed: BranchChanges,
    brief: String,
}

impl Runtime {
    /// The branch that a run works on.
    pub(crate) fn branch_of(&self, run: Option<&str>) -> Option<&str> {
        let run = self.harness.run(run?)?;
        match (&run.branch, &run.parent) {
            (Some(branch), _) => Some(branch),
            (None, Some(parent)) => self.branch_of(Some(parent)),
            (None, None) => None,
        }
    }

    /// Whether an agent's tool does this on a copy. The person's files can't change then.
    pub(crate) fn is_on_copy(&self, request: &Request) -> bool {
        request.ticket.is_some() && self.branch_of(request.run()).is_some()
    }

    /// Where the files are that a request is about.
    pub(crate) fn workspace_of(&self, request: &Request) -> Result<&Workspace, OsError> {
        match request.ticket {
            Some(_) => self.workspace_of_run(request.run()),
            None => Ok(&self.workspace),
        }
    }

    pub(crate) fn workspace_of_run(&self, run: Option<&str>) -> Result<&Workspace, OsError> {
        let Some(branch) = self.branch_of(run) else { return Ok(&self.workspace) };
        let copy = self.branches.get(branch).and_then(|it| it.workspace.as_ref());
        copy.ok_or_else(|| OsError::File(tr("the copy of your files is gone").into()))
    }

    /// Before the first turn of a run: goes on with the copy that waits in the conversation, or makes
    /// one if the person wants that.
    pub(crate) fn prepare_copy(&mut self, id: &str) {
        let Some(run) = self.harness.run(id).cloned() else { return };
        if run.parent.is_some() && self.attempt_of(id).is_none() {
            return;
        }
        let open = self.open_branch(&run.conversation).map(String::from);
        let Some(task) = self.harness.task(id) else { return };
        match (task.prompt.copies, open) {
            (Some(0), _) | (None, None) => {}
            (None | Some(1), Some(branch)) if task.prompt.attempt.is_none() => {
                // What an earlier agent left there could still put links in the way of this one. And without the
                // second step the person could keep something later that they didn't see.
                let folder = self.branches.folder(&branch);
                let is_free = self.check_reach(&branch).and_then(|()| settling::unsettle(&folder));
                if let Err(error) = is_free {
                    return self.fail_task(id, error.to_string());
                }
                let learned = self.branches.get(&branch).map(|it| it.branch.foreign.clone());
                self.learn(id, learned.unwrap_or_default());
                self.work_on(id, &branch);
                let state = self.branches.set_state(&branch, BranchState::Working);
                self.show_problem(state);
            }
            (attempts, _) => {
                let attempts = attempts.unwrap_or(1);
                task.calls.push_front(ToolCall::WorkOnCopy { attempts });
            }
        }
    }

    /// The copy that waits for the person in a conversation, unless there are several.
    fn open_branch(&self, conversation: &str) -> Option<&str> {
        let mut open = self
            .branches
            .iter()
            .map(|it| &it.branch)
            .filter(|it| it.conversation == conversation && it.state == BranchState::Ready);
        open.next().filter(|_| open.next().is_none()).map(|it| &*it.id)
    }

    fn work_on(&mut self, run: &str, branch: &str) {
        self.change_run(run, |it| it.branch = Some(branch.into()));
        self.store_run(run);
    }

    /// The tool `work_on_copy`.
    pub(crate) fn start_copy(&mut self, id: &str, attempts: usize) -> Result<Ran, String> {
        if self.branch_of(Some(id)).is_some() {
            return Ok(Ran::Now(json!("you already work on a copy")));
        }
        let Some(run) = self.harness.run(id).cloned() else { return Err("the run is over".into()) };
        let wanted = self.harness.task(id).and_then(|task| task.prompt.copies);
        if attempts > 1 && wanted == Some(attempts) {
            return self.start_attempts(id, attempts).map(Ran::Helpers);
        }
        if attempts != 1 {
            return Err("only the person can ask for several attempts".into());
        }
        if build_of(&run.window_id).is_some() {
            return Err("a build has a folder of its own already".into());
        }
        let attempt = self.attempt_of(id);
        if run.parent.is_some() && attempt.is_none() {
            return Err("a helper works where the agent works that started it".into());
        }
        let Run { conversation, request, foreign, .. } = run;
        let (run, at_ms) = (id.to_string(), (self.clock)());
        let branch =
            Branch { conversation, request, run, attempt, foreign, at_ms, ..Branch::default() };
        let branch = self.branches.add(branch);
        let (workspace, folder) = (self.workspace.clone(), self.branches.folder(&branch));
        let ticket = self.next_id();
        self.jobs.spawn(
            move || folder::make(&workspace, &folder),
            move |result| {
                let result = result.unwrap_or_else(|crash| Err(OsError::File(crash)));
                JobResult::BranchMade { branch, ticket, result }
            },
        );
        Ok(Ran::Later(ticket))
    }

    fn attempt_of(&mut self, id: &str) -> Option<Attempt> {
        self.harness.task(id)?.prompt.attempt.clone()
    }

    pub(crate) fn branch_made(&mut self, id: &str, ticket: u64, result: Result<Made, OsError>) {
        let Some(run) = self.branches.get(id).map(|it| it.branch.run.clone()) else { return };
        let is_open = self.harness.task(&run).is_some();
        match result {
            Ok(made) if is_open => {
                self.work_on(&run, id);
                let left_out = json!(made.left_out);
                let changed = self.branches.change(id, |it| {
                    (it.workspace, it.branch.left_out) = (Some(made.workspace), made.left_out);
                });
                self.show_problem(changed);
                let output = json!({ "copied": true, "left_out": left_out });
                self.results.push_back((ticket, ToolResult::ok(output)));
            }
            result => {
                let folder = self.branches.remove(id);
                self.delete_folders(vec![folder]);
                let Err(error) = result else { return };
                let wanted = self.harness.task(&run).is_some_and(|it| it.prompt.copies.is_some());
                if wanted {
                    self.fail_task(&run, error.to_string())
                } else {
                    self.results.push_back((ticket, ToolResult::error(error)))
                }
            }
        }
    }

    /// A run is over. What it did on its copy is compared, and then the person decides about it.
    pub(crate) fn leave_branch(&mut self, id: &str) {
        let Some(run) = self.harness.run(id) else { return };
        let Some(branch) = run.branch.clone() else { return };
        let learned = self.branches.learn(&branch, self.harness.foreign_of(id));
        self.show_problem(learned);
        let noted = self.branches.change(&branch, |it| it.branch.run = id.into());
        self.show_problem(noted);
        self.compare_branch(branch);
    }

    /// After a restart, for the copies on which an agent worked then.
    pub(crate) fn load_branches(&mut self) {
        let is_left = |it: &&Entry| {
            let state = it.branch.state;
            // The last one is from an older SalmOS, or its files could not be read.
            state == BranchState::Working
                || state == BranchState::Ready
                    && !settling::is_settled(&self.branches.folder(&it.branch.id))
        };
        let left = self.branches.iter().filter(is_left);
        let left: Vec<String> = left.map(|it| it.branch.id.clone()).collect();
        for id in left {
            let state = self.branches.set_state(&id, BranchState::Working);
            self.show_problem(state);
            self.compare_branch(id);
        }
        self.forget_old_branches();
    }

    /// Fails when something can still reach a copy that waits for the person, and tries again to move it away.
    pub(super) fn check_reach(&mut self, branch: &str) -> Result<(), OsError> {
        let reach = self.branches.out_of_reach(branch);
        let state = self.branches.get(branch).map(|it| it.branch.state);
        if reach.is_err() && state == Some(BranchState::Ready) {
            self.branches.set_state(branch, BranchState::Working)?;
            self.compare_branch(branch.into());
        }
        reach
    }

    fn compare_branch(&mut self, branch: String) {
        let (workspace, folder) = (self.workspace.clone(), self.branches.folder(&branch));
        let work = move || {
            // A file can change just then.
            (1..TRIES)
                .find_map(|_| settling::settle(&folder).ok())
                .map_or_else(|| settling::settle(&folder), Ok)?;
            let comparison = Comparison::new(&workspace, &folder)?;
            let (files, more) = comparison.files(&workspace);
            Ok(Compared { changed: comparison.changes(&files), brief: brief(&files, more) })
        };
        self.jobs.spawn(work, move |result| {
            let result = result.unwrap_or_else(|crash| Err(OsError::File(crash)));
            JobResult::BranchCompared { branch, result }
        });
    }

    pub(crate) fn branch_compared(&mut self, id: &str, result: Result<Compared, OsError>) {
        self.version += 1;
        let compared = match result {
            Ok(compared) => compared,
            Err(error) => {
                let state = self.branches.set_state(id, BranchState::Ready);
                self.show_problem(state.and(Err(error)));
                return;
            }
        };
        // Its run still has the answer.
        if compared.changed.files() == 0 {
            let folder = self.branches.remove(id);
            return self.delete_folders(vec![folder]);
        }
        let changed = self.branches.change(id, |it| {
            (it.branch.changed, it.branch.state) = (compared.changed, BranchState::Ready);
            (it.brief, it.is_with_program) = (compared.brief, false);
        });
        self.show_problem(changed);
        self.announce_copy();
    }

    /// The window with the copies looks at them again.
    pub(super) fn announce_copy(&mut self) {
        // What it asks for depends on the state of the copy.
        self.observe();
        self.announce_changed_files();
    }

    pub(crate) fn show_problem(&mut self, result: Result<(), OsError>) {
        if let Err(error) = result {
            self.show_error("", error.to_string());
        }
    }
}
