//! What the person does with a copy: they look at it, keep what they want of it, discard it, or bring it
//! back. An agent can do none of that.
//!
//! What they keep is one step in the history of the run that made it, so Undo takes it back.

use std::path::PathBuf;

use os_core::{
    Branch, BranchChanges, BranchState, Capability, Command, Message, OsError, tr, tr_with,
};
use serde_json::json;

use super::compare::Comparison;
use super::keep;
use crate::effects::{Outcome, Request};
use crate::harness::cut_line;
use crate::history::Step;
use crate::jobs::JobResult;
use crate::runtime::Runtime;

pub(crate) const BRANCH_READ: &str = "branch_read";
/// How much of a request the history shows.
const MAX_REQUEST: usize = 60;

/// Slow work for a command.
type Work = Box<dyn FnOnce() -> Result<Outcome, OsError> + Send>;

impl Runtime {
    /// `os.keep_branch`, `os.discard_branch` and `os.reopen_branch`.
    pub(crate) fn decide_about_branch(&mut self, message: &Message) -> Result<(), OsError> {
        let id = message.text("branch").or_else(|| message.text("arg")).unwrap_or_default();
        let branch = self.known_branch(id)?.clone();
        let is_open = branch.state == BranchState::Ready;
        match message.msg_type.as_str() {
            "os.reopen_branch" if branch.state == BranchState::Discarded => {
                self.branches.change(id, |it| {
                    (it.branch.state, it.branch.decided_ms) = (BranchState::Ready, None);
                })?;
                self.announce_copy();
            }
            "os.discard_branch" if is_open => self.discard(id)?,
            "os.keep_branch" if is_open => return self.keep_branch(message, &branch),
            _ if branch.state == BranchState::Working => {
                return Err(OsError::Invalid(tr("an agent still works on this copy").into()));
            }
            _ => return Err(OsError::Invalid(tr("this copy is not open any more").into())),
        }
        self.version += 1;
        Ok(())
    }

    fn known_branch(&self, id: &str) -> Result<&Branch, OsError> {
        let entry = self.branches.get(id).map(|it| &it.branch);
        entry.ok_or_else(|| OsError::Invalid(format!("there is no copy `{id}`")))
    }

    fn discard(&mut self, id: &str) -> Result<(), OsError> {
        let now = (self.clock)();
        self.branches.change(id, |it| {
            (it.branch.state, it.branch.decided_ms) = (BranchState::Discarded, Some(now));
        })?;
        self.forget_old_branches();
        Ok(())
    }

    fn keep_branch(&mut self, message: &Message, branch: &Branch) -> Result<(), OsError> {
        let paths = |name: &str| {
            let list = message.payload[name].as_array().into_iter().flatten();
            list.filter_map(|it| it.as_str().map(String::from)).collect::<Vec<_>>()
        };
        if let Err(error) = self.branches.out_of_reach(&branch.id) {
            self.branches.set_state(&branch.id, BranchState::Working)?;
            self.compare_branch(branch.id.clone());
            return Err(error);
        }
        let command = Command::KeepBranch {
            branch: branch.id.clone(),
            leave: paths("leave"),
            replace: paths("replace"),
        };
        let step = Step {
            actor: message.actor.clone(),
            seq: self.last_seq(),
            label: String::new(),
            why: None,
            run: Some(branch.run.clone()),
            from_timer: false,
        };
        let request = Request {
            actor: message.actor.clone(),
            window_id: message.window_id.clone(),
            command,
            code_was_patched: self.runs_agent_code(&message.window_id),
            step: Some(step),
            ticket: None,
        };
        self.submit(request, &[Capability::Desktop]);
        Ok(())
    }

    /// Reads or keeps a copy, for the command that asks for it.
    pub(crate) fn branch_work(&mut self, command: &Command) -> Result<Work, OsError> {
        let (Command::ReadBranch { branch: id } | Command::KeepBranch { branch: id, .. }) = command
        else {
            return Err(OsError::Invalid("this is not about a copy".into()));
        };
        self.branches.out_of_reach(id)?;
        let branch = self.known_branch(id)?;
        let (state, id) = (branch.state, branch.id.clone());
        let (workspace, folder) = (self.workspace.clone(), self.branches.folder(&id));
        if let Command::KeepBranch { leave, replace, .. } = command {
            if state != BranchState::Ready {
                return Err(OsError::Invalid(tr("this copy is not open any more").into()));
            }
            self.history.end_future(self.store.as_mut())?;
            // Only in memory: after a crash the person has to decide again.
            self.branches.set_state(&id, BranchState::Working)?;
            let (leave, replace) = (leave.clone(), replace.clone());
            return Ok(Box::new(move || {
                let (change, kept) = keep::keep(&workspace, &folder, &leave, &replace)?;
                let (payload, change) = (json!({ "kept": kept }), Some(change));
                Ok(Outcome { payload, change, files_changed: true, ..Outcome::default() })
            }));
        }
        Ok(Box::new(move || {
            let comparison = Comparison::new(&workspace, &folder)?;
            let (files, more) = comparison.files(&workspace);
            let changed = comparison.changes(&files);
            let payload = json!({ "branch": id, "files": files, "more": more, "changed": changed });
            Ok(Outcome { msg_type: BRANCH_READ, payload, ..Outcome::default() })
        }))
    }

    /// The person looked at a copy, or kept something of it.
    pub(crate) fn branch_work_ended(
        &mut self,
        request: &mut Request,
        result: &Result<Outcome, OsError>,
    ) {
        let done = match (&request.command, result) {
            (Command::ReadBranch { branch }, Ok(outcome)) => {
                // A window that has just opened for it doesn't know the copies yet.
                self.observe();
                let changed =
                    serde_json::from_value::<BranchChanges>(outcome.payload["changed"].clone());
                let is_ready =
                    self.known_branch(branch).is_ok_and(|it| it.state == BranchState::Ready);
                match changed {
                    Ok(changed) if is_ready => self.branches.compared(branch, changed),
                    _ => Ok(()),
                }
            }
            (Command::KeepBranch { branch, .. }, Ok(outcome)) => {
                let kept = outcome.payload["kept"].as_u64().unwrap_or_default() as usize;
                if let Some(step) = &mut request.step {
                    step.label = self.kept_label(branch, kept);
                }
                self.was_kept(branch, kept)
            }
            (Command::KeepBranch { branch, .. }, Err(_)) => {
                self.branches.set_state(branch, BranchState::Ready)
            }
            _ => Ok(()),
        };
        self.show_problem(done);
    }

    /// The other attempts at the same request are discarded with it.
    fn was_kept(&mut self, id: &str, kept: usize) -> Result<(), OsError> {
        let now = (self.clock)();
        let of = self.known_branch(id)?.attempt.as_ref().map(|it| it.of.clone());
        self.branches.change(id, |it| {
            (it.branch.state, it.branch.decided_ms) = (BranchState::Kept, Some(now));
            it.branch.kept = Some(kept);
        })?;
        let is_other = |it: &Branch| {
            let is_same = it.attempt.as_ref().is_some_and(|it| Some(&it.of) == of.as_ref());
            is_same && it.state == BranchState::Ready
        };
        let others = self.branches.iter().filter(|it| is_other(&it.branch));
        let others: Vec<String> = others.map(|it| it.branch.id.clone()).collect();
        others.iter().try_for_each(|other| self.discard(other))
    }

    /// The words for the history.
    fn kept_label(&self, branch: &str, files: usize) -> String {
        let request = self.known_branch(branch).map(|it| &*it.request).unwrap_or_default();
        let request = cut_line(request, MAX_REQUEST);
        match files {
            1 => tr_with("Kept 1 file of “{request}”", &[("request", &request)]),
            _ => tr_with(
                "Kept {count} files of “{request}”",
                &[("count", &files), ("request", &request)],
            ),
        }
    }

    pub(super) fn forget_old_branches(&mut self) {
        let folders = self.branches.remove_old((self.clock)());
        self.delete_folders(folders);
    }

    /// They can be large.
    pub(super) fn delete_folders(&mut self, folders: Vec<PathBuf>) {
        if folders.is_empty() {
            return;
        }
        let delete = move || folders.iter().for_each(|it| drop(std::fs::remove_dir_all(it)));
        self.jobs.spawn(delete, |_| JobResult::Deleted);
    }
}
