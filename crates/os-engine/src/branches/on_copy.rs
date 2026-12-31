//! What an agent on a copy may do and has to know, and how another agent reads what it changed.

use os_core::{Attempt, Branch, BranchFile, DiffKind, ToolCall};

use crate::harness::cut_middle;
use crate::runtime::Runtime;

/// How much another agent gets to read of what changed, in bytes.
const MAX_BRIEF: usize = 4_000;

/// For a program of others, which has the copy as its folder and the windows through the tools of SalmOS.
const FOR_OTHERS: &str = "Your folder is a copy of the person's files, and nothing outside of it can change. \
    The windows show the real files, not the copy. So change a file that is open in a window through that window, \
    with `send_message`, and all other files in your folder. The person sees what you change in a window at once. \
    At the end they look at what you changed in your folder, and keep it or not. Say in your last answer what \
    to look at first, and not that it is done in their files.";

impl Runtime {
    /// Fails for what an agent can't do on a copy, because it would change something else.
    pub(crate) fn check_on_copy(&self, id: &str, call: &ToolCall) -> Result<(), String> {
        let is_reply = matches!(call, ToolCall::Reply { .. } | ToolCall::WorkOnCopy { .. });
        if self.has_attempts(id) && !is_reply {
            return Err("the attempts are ready, and the person decides about them. Only compare \
                        them now, with `reply`"
                .into());
        }
        // What it started still runs, and could put a link in the way while SalmOS opens a file for it, with all rights of
        // the person. Its own tools can do the same, and only in the copy.
        let is_other = self.harness.run(id).is_some_and(|run| !run.program.is_empty());
        if is_other && self.edits_in_copy(id, call) {
            return Err("use your own tools for files and commands".into());
        }
        let only_reads = match call {
            ToolCall::UseService { name, .. } => {
                self.links.words(name).is_some_and(|(_, only_reads)| only_reads)
            }
            ToolCall::SendMessage { .. }
            | ToolCall::HandOver { .. }
            | ToolCall::PatchWindow { .. }
            | ToolCall::ScheduleEvent { .. }
            | ToolCall::StartBuild { .. } => false,
            _ => true,
        };
        // The copy is there because of what a program of others does by itself. What it does to a window goes
        // through the gate like all else, and Undo takes it back.
        if only_reads || is_other || self.branch_of(Some(id)).is_none() {
            return Ok(());
        }
        Err("you work on a copy of the person's files, and there is no copy of anything else. Do \
             what you can with `fs_ops` and `run_command`, and say in `reply` what is left"
            .into())
    }

    /// What an agent on a copy has to know at every turn.
    pub(crate) fn about_copy(&mut self, id: &str) -> Option<String> {
        let branch = self.branch_of(Some(id))?;
        let Branch { left_out, attempt, .. } = &self.branches.get(branch)?.branch;
        let is_other = self.harness.run(id).is_some_and(|run| !run.program.is_empty());
        let mut text = String::from(if is_other {
            FOR_OTHERS
        } else {
            "You work on a copy of the person's files. `fs_ops` and `run_command` see and change only \
             the copy, so nothing there needs a question. The windows show the real files. Nobody sees \
             what you did until you are done: then the person looks at the changes and keeps them or \
             not. Say in `reply` what is different and what to look at first, and not that it is done \
             in their files."
        });
        if !left_out.is_empty() {
            text +=
                &format!(" These private or large files are not in it: {}.", left_out.join(", "));
        }
        if let Some(Attempt { number, .. }) = attempt {
            text += &format!(
                " This is attempt {number}. Other agents try the same request on copies of their own, \
                 and the person picks one. {}",
                match number {
                    1 => "Do it in the way that is the most obvious to you.",
                    2 => "Do not take the most obvious way: look for a simpler one.",
                    _ => "Do not take the most obvious way: look for one that is bolder.",
                }
            );
        }
        Some(text)
    }

    /// Whether a tool call reads or changes files, which a run on a copy does in the copy.
    pub(crate) fn edits_in_copy(&self, id: &str, call: &ToolCall) -> bool {
        let is_about_files = matches!(call, ToolCall::FsOps { .. } | ToolCall::RunCommand { .. });
        is_about_files && self.branch_of(Some(id)).is_some()
    }
}

/// The changes as an agent reads them.
pub(super) fn brief(files: &[BranchFile], more: usize) -> String {
    let mut text = String::new();
    for file in files {
        let was = file.was.as_ref().map(|was| format!(" (was {was})")).unwrap_or_default();
        text += &format!(
            "{:?} {}{was} +{} -{}\n",
            file.change, file.path, file.lines_added, file.lines_removed
        );
    }
    if more > 0 {
        text += &format!("and {more} more\n");
    }
    for file in files.iter().filter(|file| !file.lines.is_empty()) {
        text += &format!("\n{}\n", file.path);
        for line in &file.lines {
            text += &format!("{}{}\n", sign(line.kind), line.text);
        }
        if text.len() > 2 * MAX_BRIEF {
            break;
        }
    }
    cut_middle(&text, MAX_BRIEF)
}

fn sign(kind: DiffKind) -> &'static str {
    match kind {
        DiffKind::Added => "+",
        DiffKind::Removed => "-",
        _ => " ",
    }
}
