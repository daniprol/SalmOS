//! What happens after a command: the window or the agent that waits hears of it, and the history gets
//! what changed. Also takes in what the background jobs bring back.

use os_core::{Actor, ChangeKind, Command, MailNews, MarketAction, Message, OsError, ToolResult};
use serde_json::{Value, json};

use super::{NEWS, Outcome, Request, command_name, copies, is_slow_change};
use crate::apps::{LETTER, MAIL_ID};
use crate::harness::brief;
use crate::jobs::JobResult;
use crate::runtime::{Cause, Runtime};

impl Runtime {
    /// Reports the result of a request to whoever waits for it, and records what it changed.
    pub(crate) fn finish(&mut self, request: Request, result: Result<Outcome, OsError>) {
        self.version += 1;
        // Nothing of the person has changed there.
        let is_on_copy = self.is_on_copy(&request);
        let result = match result {
            Ok(outcome) => self.record_outcome(&request, outcome),
            Err(error) => Err(error),
        };
        match result {
            Ok(outcome) => {
                self.mark_reader(&request, &outcome.payload);
                self.remember_private(&request);
                match request.ticket {
                    Some(ticket) => {
                        let result = ToolResult::ok(outcome.payload);
                        let result = ToolResult { pictures: outcome.pictures, ..result };
                        self.results.push_back((ticket, result));
                    }
                    None if outcome.msg_type.is_empty() => {}
                    None => self.reply(&request, outcome.msg_type, outcome.payload),
                }
                if outcome.files_changed && !is_on_copy {
                    self.announce_changed_files();
                }
                if let Command::Market { action: MarketAction::Check { .. } } = request.command {
                    self.read_checks();
                }
            }
            Err(error) => {
                self.note_needed_by(&request);
                if request.ticket.is_none() && !self.shows_problem(&request) {
                    self.set_error(&request.window_id, Some(error.to_string()));
                }
                self.report_failure(&request, &error);
                // Others may be gone all the same.
                if matches!(request.command, Command::EmptyBin { .. }) {
                    self.announce_changed_files();
                }
            }
        }
    }

    /// Marks the files that a command changed, and records the change in the history. A copy has
    /// no history: nothing of the person changed there.
    fn record_outcome(
        &mut self,
        request: &Request,
        mut outcome: Outcome,
    ) -> Result<Outcome, OsError> {
        let is_on_copy = self.is_on_copy(request);
        let change = outcome.change.take();
        if let Some(change) = &change {
            self.mark_changed_files(request, change);
        }
        if let Some(change) = change
            && !is_on_copy
        {
            if let ChangeKind::FileRenamed { path, new_path } = &change {
                self.move_icons(path, new_path)?;
            }
            if let Some(path) = outcome.made_folder.take() {
                self.record_file_change(request, ChangeKind::PathMade { path, kept: None })?;
            }
            self.record_file_change(request, change)?;
        }
        // No window shows what the agent's commands print, so the person finds it in History.
        if request.ticket.is_some() && matches!(request.command, Command::RunShell { .. }) {
            let output = brief(&outcome.payload);
            self.log(Message::new(Actor::System, &request.window_id, "os.result", output))?;
        }
        Ok(outcome)
    }

    /// Whether the app says itself that a website gave nothing. An app with many websites always has one
    /// that doesn't answer, and that is no mistake of the app.
    fn shows_problem(&self, request: &Request) -> bool {
        let window = self.windows.get(&request.window_id);
        matches!(request.command, Command::Fetch { .. })
            && window.is_some_and(|window| window.wants("effect_failed"))
    }

    /// Tells the app or the agent that its command did not happen.
    pub(crate) fn report_failure(&mut self, request: &Request, error: &OsError) {
        match request.ticket {
            Some(ticket) => self.results.push_back((ticket, ToolResult::error(error))),
            None => {
                self.tell_agent(request, error);
                let cmd = command_name(&request.command);
                let payload = json!({ "cmd": cmd, "error": error.to_string() });
                self.reply(request, "effect_failed", payload);
            }
        }
    }

    /// Tells every window that shows files to look again. Those windows understand
    /// `files_changed`, and answer it with a new `ListDir`. A trial has other files.
    pub(crate) fn announce_changed_files(&mut self) {
        self.renew_documents();
        self.forget_files();
        self.look_at_awaited_files();
        let windows = self.windows.iter().chain(self.windows.parts());
        let windows =
            windows.filter(|window| window.trial.is_none() && window.wants_files_changed());
        let ids: Vec<String> = windows.map(|window| window.id.clone()).collect();
        for id in ids {
            if !self.will_refresh(&id) {
                self.enqueue(files_changed(&id), Cause::PartOf(None));
            }
        }
    }

    /// Takes in what a background job brought back.
    pub(crate) fn finish_job(&mut self, job: JobResult) {
        match job {
            JobResult::Command { request, result } => self.finish_command_job(*request, result),
            JobResult::Output { request, latest } => self.show_output(&request, &latest),
            JobResult::Answer { task_id, window_id, answer, usage } => {
                self.note_costs(&window_id, Some(&task_id), usage);
                self.take_answer(&task_id, answer);
            }
            JobResult::WentOn { task_id, window_id, answer, asked, usage } => {
                self.note_costs(&window_id, Some(&task_id), usage);
                self.take_quick_answer(&task_id, answer, &asked);
            }
            JobResult::Found { task_id, window_id, found, usage } => {
                self.note_costs(&window_id, Some(&task_id), usage);
                self.take_found(&task_id, found);
            }
            JobResult::Progress { task_id, news } => self.take_progress(&task_id, &news),
            JobResult::Ideas { number, window_id, ideas, usage } => {
                self.take_ideas(number, &window_id, ideas, usage);
            }
            JobResult::LetterRead { agent, window_id, problem, usage } => {
                self.note_costs(&window_id, None, usage);
                self.note_letter_model(agent, &window_id, problem.as_ref());
            }
            JobResult::BuildChecked { build, version, report, ticket } => {
                let result = ticket.map(|ticket| (ticket, ToolResult::ok(report.for_agent())));
                self.results.extend(result);
                self.take_report(&build, version, report);
            }
            JobResult::AppTried { ticket, code, change, tried } => {
                self.app_tried(ticket, &code, &change, tried);
            }
            JobResult::BranchMade { branch, ticket, result } => {
                self.branch_made(&branch, ticket, result);
            }
            JobResult::BranchCompared { branch, result } => self.branch_compared(&branch, result),
            JobResult::Brought { arrival, result } => self.brought(*arrival, result),
            JobResult::Deleted => {}
            JobResult::Caller(news) => self.hear_caller(news),
            JobResult::Joined { number, result } => self.joined(number, result),
            JobResult::Checked { agent, result } => self.note_connection(agent, result),
            JobResult::Secret { name, is_there, result } => {
                self.secret_kept(name, is_there, result);
            }
            JobResult::SignInOpened { service, number, page } => {
                self.sign_in_opened(service, number, page);
            }
            JobResult::SignedIn { service, number, result } => {
                self.signed_in(&service, number, result);
            }
            JobResult::ServersAdded { result, connect } => self.servers_added(result, connect),
            JobResult::ServersFound { words, result } => self.servers_found(&words, result),
            JobResult::News { app, payload } => {
                self.hear_news(app, &payload);
                self.spread_news(app, payload);
            }
            JobResult::People(news) => self.take_people_news(news),
            JobResult::Checks { server, list } => self.keep_checks(server, list),
            JobResult::Versions(found) => {
                if let Err(error) = self.keep_versions(found) {
                    self.show_error("", error.to_string());
                }
            }
            JobResult::DocumentRead(read) => self.document_read(*read),
            JobResult::DocumentWritten(written) => self.document_written(*written),
            JobResult::PicturesFound(found) => self.pictures_found(found),
            JobResult::WordsChecked { language, result } => self.words_checked(language, result),
            JobResult::Suggested { language, word, suggestions } => {
                self.suggested(language, word, suggestions);
            }
            JobResult::Files(files) => self.take_files(files),
            JobResult::Calculated { path, version, result } => {
                self.show_results(&path, version, result);
            }
            JobResult::Lines { number, lines } => self.take_lines(number, lines),
        }
    }

    /// A command that ran on a background thread is done.
    fn finish_command_job(&mut self, mut request: Request, result: Result<Outcome, OsError>) {
        let mut running = self.running.iter();
        if let Some(index) = running.position(|seq| request.belongs_to(*seq)) {
            self.running.swap_remove(index);
        }
        let result = result.and_then(|outcome| self.put_picture(&request, outcome));
        self.mark_answer(&request, &result);
        let touched = self.program_ended(&request);
        if matches!(request.command, Command::RunShell { .. }) && request.ticket.is_none() {
            self.look_at_other_agents();
        }
        // Before some of it is left out of the history: the files are there all the same.
        if let Ok(Outcome { change: Some(change), .. }) = &result {
            self.mark_changed_files(&request, change);
        }
        self.branch_work_ended(&mut request, &result);
        // The person went back while it ran. A new step would end what they can redo.
        let is_slow = is_slow_change(&request.command);
        let is_too_late = self.history.keeps_future() && !is_slow;
        self.copying -= usize::from(is_slow && request.actor.is_owner());
        let result = result.map(|mut outcome| {
            let change = outcome.change.filter(|_| !is_too_late);
            outcome.change = change.and_then(|it| copies::without(it, &touched));
            outcome
        });
        let has_news = result.as_ref().is_ok_and(|outcome| !outcome.msg_type.is_empty());
        self.hand_is_free(&request, has_news);
        self.finish(request, result);
    }

    /// News for an app, such as a new mail, goes to each of its windows.
    fn spread_news(&mut self, app: &str, mut payload: Value) {
        if let Some(fields) = payload.as_object_mut() {
            fields.entry("at_ms").or_insert_with(|| json!((self.clock)()));
        }
        let windows = self.windows.iter().chain(self.windows.parts());
        let windows = windows.filter(|window| window.app_id == app);
        let ids: Vec<String> = windows.map(|window| window.id.clone()).collect();
        for id in ids {
            let news = Message::new(Actor::System, id, NEWS, payload.clone());
            self.enqueue(news, Cause::PartOf(None));
        }
    }

    /// Whoever waits for a letter hears of it, also while no window of Mail is open. In a conversation the latest letter
    /// is from the last person.
    fn hear_news(&mut self, app: &str, payload: &Value) {
        if app != MAIL_ID {
            return;
        }
        let Ok(MailNews::New { rows, .. }) = serde_json::from_value(payload.clone()) else {
            return;
        };
        for row in rows {
            let from = row.people.last().map(|it| it.address.clone()).unwrap_or_default();
            let fields = [("from", json!(from)), ("thread", json!(row.thread))];
            self.hear(app, LETTER, &fields.map(|(name, it)| (name.to_string(), it)).into());
        }
    }

    fn reply(&mut self, request: &Request, msg_type: &str, mut payload: Value) {
        if self.app(&request.window_id).is_some() {
            self.without_folder(&request.window_id, &mut payload);
            let message = Message::new(Actor::System, &request.window_id, msg_type, payload);
            self.enqueue(message, Cause::PartOf(request.step.clone()));
        }
    }
}

pub(crate) fn files_changed(window_id: &str) -> Message {
    Message::new(Actor::System, window_id, "files_changed", json!({}))
}
