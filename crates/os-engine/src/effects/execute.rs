//! [`Runtime::execute`]: runs a request that passed the gate.
//!
//! Slow work starts on a background thread in [`Runtime::start_in_background`], and
//! [`Runtime::finish_job`] gets its result later. Quick work happens at once in
//! [`Runtime::carry_out_now`], and its result goes straight to [`Runtime::finish`].

use os_core::{Change, Command, OsError};
use serde_json::json;

use super::{CHANGES_READ, Outcome, Request, THEME_READ, files, is_slow_change, looks_at_files};
use crate::callers::scope_of;
use crate::compare::compare_changes;
use crate::history::revert::is_work_of;
use crate::jobs::JobResult;
use crate::runtime::Runtime;
use crate::search::files as search_files;

impl Runtime {
    /// Runs a request that is allowed.
    pub(crate) fn execute(&mut self, request: Request) {
        // A file must not have less than the screen shows, whoever looks at it now.
        if looks_at_files(&request.command) {
            self.save_all_documents();
        }
        let Some(request) = self.start_in_background(request) else {
            return;
        };
        let result = self.carry_out_now(&request);
        self.finish(request, result);
    }

    /// Starts the slow commands. Each one finishes by itself: on a background thread, or at once
    /// when it can't start. Gives the request back when it is quick, for [`Runtime::carry_out_now`].
    fn start_in_background(&mut self, request: Request) -> Option<Request> {
        match &request.command {
            Command::RunShell { .. } => self.run_shell(request),
            Command::Browse { action, .. } => {
                let action = action.clone();
                self.browse(request, action);
            }
            Command::Fetch { address } => {
                let address = address.clone();
                self.fetch(request, address);
            }
            Command::ReadPackage { address } => {
                let address = address.clone();
                self.read_package(request, address);
            }
            Command::ReadFolder { path } => {
                let path = path.clone();
                self.read_skill_folder(request, path);
            }
            Command::FindSkills => self.find_skills(request),
            Command::Market { action } => {
                let action = action.clone();
                self.use_market(request, action);
            }
            Command::ReadUpdate { app } => {
                let app = app.clone();
                self.read_update(request, &app);
            }
            Command::Mail { action } => {
                let action = action.clone();
                self.use_mail(request, action);
            }
            Command::OpenPicture { path, page } if request.ticket.is_some() => {
                let (path, page) = (path.clone(), *page);
                self.look_at_paper(request, path, page);
            }
            Command::OpenPicture { path, page } => {
                let (path, page) = (path.clone(), *page);
                self.open_picture(request, path, page);
            }
            Command::Compute { files, input } => {
                let (files, input) = (files.clone(), input.clone());
                self.compute(request, &files, input);
            }
            Command::Dictionary { language, get } => {
                let (language, get) = (*language, *get);
                self.dictionary(request, language, get);
            }
            Command::AskPeople { people, question } => {
                let (people, question) = (people.clone(), question.clone());
                self.ask_people(request, &people, &question);
            }
            Command::UseService { .. } => match self.service_work(&request.command) {
                Ok(work) => self.run_in_background(request, work),
                Err(error) => self.finish(request, Err(error)),
            },
            Command::CopyPath { .. } => match self.workspace_of(&request).cloned() {
                Ok(workspace) => {
                    let command = request.command.clone();
                    self.copy_in_background(request, move || {
                        files::carry_out(&workspace, &command)
                    });
                }
                Err(error) => self.finish(request, Err(error)),
            },
            Command::ExportDocument { .. } => match self.export(&request) {
                Ok(work) => self.copy_in_background(request, work),
                Err(error) => self.finish(request, Err(error)),
            },
            Command::InsertPicture { .. } => match self.picture_to_insert(&request) {
                Ok(work) => self.copy_in_background(request, work),
                Err(error) => self.finish(request, Err(error)),
            },
            Command::FindFiles { path, words, every_line } => {
                let (path, words, every_line) = (path.clone(), words.clone(), *every_line);
                let workspace = self.workspace_of(&request);
                let root = workspace.and_then(|workspace| {
                    workspace.folder(&path)?;
                    Ok(workspace.root().to_path_buf())
                });
                let root = match root {
                    Ok(root) => root,
                    Err(error) => {
                        self.finish(request, Err(error));
                        return None;
                    }
                };
                self.run_in_background(request, move || {
                    Ok(Outcome {
                        msg_type: "files_found",
                        payload: search_files::answer(&root, &path, &words, every_line),
                        ..Outcome::default()
                    })
                });
            }
            // A document in another format, such as a Word file, is read as text on a background thread.
            Command::ReadFile { path, lines } if self.has_format(path) => {
                match self.read_as_text(&request, path, *lines) {
                    Ok(work) => self.run_in_background(request, work),
                    Err(error) => self.finish(request, Err(error)),
                }
            }
            Command::ReadFile { path, lines } if self.has_words_of_paper(path) => {
                let (path, lines) = (path.clone(), *lines);
                self.read_paper(request, path, lines);
            }
            Command::ReadBranch { .. } | Command::KeepBranch { .. } => {
                match self.branch_work(&request.command) {
                    Ok(work) => {
                        self.copying += usize::from(is_slow_change(&request.command));
                        self.run_in_background(request, work);
                    }
                    Err(error) => self.finish(request, Err(error)),
                }
            }
            _ => return Some(request),
        }
        None
    }

    /// Carries out a quick command at once.
    fn carry_out_now(&mut self, request: &Request) -> Result<Outcome, OsError> {
        match &request.command {
            Command::Send { .. }
            | Command::Schedule { .. }
            | Command::AskAgent { .. }
            | Command::Notify { .. }
            | Command::Tell { .. }
            | Command::OpenPath { .. }
            | Command::ReportError { .. } => self.pass_on(request),
            Command::OpenDocument { .. }
            | Command::CloseDocument { .. }
            | Command::EditDocument { .. }
            | Command::FindInDocument { .. }
            | Command::OutlineDocument { .. }
            | Command::ReadCells { .. } => self.use_document(request),
            Command::WriteFile { path, content } if self.has_format(path) => {
                self.make_document(request, path, content)
            }
            Command::ListDir { .. }
            | Command::ReadFile { .. }
            | Command::WriteFile { .. }
            | Command::DeletePath { .. }
            | Command::RenamePath { .. }
            | Command::MakeFolder { .. }
            | Command::ListBin
            | Command::RestorePath { .. }
            | Command::EmptyBin { .. } => {
                let workspace = self.workspace_of(request)?;
                files::carry_out(workspace, &request.command)
            }
            Command::ReadChanges { from, to, run } => {
                Ok(self.read_changes(request, *from, *to, run.as_deref()))
            }
            Command::Chat { action } => self.chat(request, action.clone()),
            Command::AnswerPerson { talk, text, sources } => {
                self.answer_person(&talk.clone(), &text.clone(), sources.clone())
            }
            Command::Copy { text } => {
                self.to_copy = Some(text.clone());
                Ok(Outcome::default())
            }
            Command::ReadBuild { build } => self.read_build(build),
            Command::ReadSkill { skill, file } => self.show_skill(skill, file),
            Command::ReadTheme { source } => Ok(Outcome {
                msg_type: THEME_READ,
                payload: self.read_theme(source),
                ..Outcome::default()
            }),
            Command::LetIn { caller, window, space, all, .. } => {
                let scope = scope_of(window.clone(), space.clone(), *all);
                let payload = self.let_in(caller, scope)?;
                Ok(Outcome { payload, ..Outcome::default() })
            }
            // The program does it itself.
            Command::LetProgram { .. } => {
                Ok(Outcome { payload: json!("allowed"), ..Outcome::default() })
            }
            // These are slow, and [`Runtime::start_in_background`] took them already.
            Command::RunShell { .. }
            | Command::Browse { .. }
            | Command::Fetch { .. }
            | Command::ReadPackage { .. }
            | Command::ReadFolder { .. }
            | Command::FindSkills
            | Command::Market { .. }
            | Command::ReadUpdate { .. }
            | Command::Mail { .. }
            | Command::OpenPicture { .. }
            | Command::Compute { .. }
            | Command::Dictionary { .. }
            | Command::AskPeople { .. }
            | Command::UseService { .. }
            | Command::CopyPath { .. }
            | Command::ExportDocument { .. }
            | Command::InsertPicture { .. }
            | Command::FindFiles { .. }
            | Command::ReadBranch { .. }
            | Command::KeepBranch { .. } => Err(OsError::Invalid(format!(
                "{} runs on a background thread",
                super::command_name(&request.command)
            ))),
        }
    }

    /// What changed between two positions of the history, as lines to compare. With `run`, only
    /// what that run of an agent and its helpers changed.
    fn read_changes(
        &mut self,
        request: &Request,
        from: usize,
        to: usize,
        run: Option<&str>,
    ) -> Outcome {
        let family = run.map(|run| self.harness.family(run));
        let mut changes: Vec<(usize, Change)> = Vec::new();
        for (index, change) in (from..).zip(self.history.part(from..to)) {
            let is_wanted = match &family {
                Some(family) => is_work_of(family, change),
                None => true,
            };
            if is_wanted {
                changes.push((index, change.clone()));
            }
        }
        let changes = self.with_whole_texts(changes);
        let changes = self.without_private(request, changes);
        let lines = compare_changes(&changes, &self.workspace);
        Outcome {
            msg_type: CHANGES_READ,
            payload: json!({ "from": from, "to": to, "lines": lines }),
            ..Outcome::default()
        }
    }

    /// The same as [`Runtime::run_in_background`] for work that makes files. Undo waits for it.
    fn copy_in_background(
        &mut self,
        request: Request,
        work: impl FnOnce() -> Result<Outcome, OsError> + Send + 'static,
    ) {
        if request.actor.is_owner() {
            // It is something new, although the history gets it only at the end.
            if let Err(error) = self.history.end_future(self.store.as_mut()) {
                return self.finish(request, Err(error));
            }
            self.copying += 1;
        }
        self.run_in_background(request, work);
    }

    /// Does slow work for a request on a thread of its own. `finish_job` gets the result.
    pub(crate) fn run_in_background(
        &mut self,
        request: Request,
        work: impl FnOnce() -> Result<Outcome, OsError> + Send + 'static,
    ) {
        self.running.extend(request.step.as_ref().map(|step| step.seq));
        self.jobs.spawn(work, move |result| {
            let result = result.unwrap_or_else(|crash| Err(OsError::Invalid(crash)));
            JobResult::Command { request: Box::new(request), result }
        });
    }
}
