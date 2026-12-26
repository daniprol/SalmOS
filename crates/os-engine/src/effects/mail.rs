//! The person's mail. The engine behind it is an adapter, see [`os_core::Mail`], and slow, so it works on
//! a background thread. It never sees the workspace: files go in and out here.

use std::sync::Arc;

use os_core::{Mail, MailAction, MailAnswer, OsError, tr};
use serde_json::json;

use super::{Outcome, Request, Workspace};
use crate::apps::MAIL_ID;
use crate::jobs::JobResult;
use crate::runtime::Runtime;

/// The answer to [`os_core::Command::Mail`]: `{ action, answer, at_ms }`, or `{ action, problem, at_ms }`.
pub(crate) const MAIL_ANSWERED: &str = "mail_answered";
/// So long a letter waits before it leaves, and the person can take it back.
const SECOND_THOUGHTS_MS: u64 = 10_000;
/// Where files of letters go in the workspace.
const DOWNLOADS: &str = "Downloads";

impl Runtime {
    /// Connects the accounts. What comes from there goes to every window of Mail.
    pub(crate) fn start_mail(&mut self) {
        let Some(mail) = self.mail.clone() else { return };
        let report = self.jobs.reporter();
        (mail.start)(Arc::new(move |news| {
            report(JobResult::News { app: MAIL_ID, payload: json!(news) });
        }));
    }

    pub(super) fn use_mail(&mut self, request: Request, mut action: MailAction) {
        let Some(mail) = self.mail.clone() else {
            let error = OsError::Denied(tr("this SalmOS has no mail").into());
            return self.finish(request, Err(error));
        };
        let now = (self.clock)();
        if let MailAction::Send { at_ms, .. } = &mut action
            && *at_ms == 0
        {
            *at_ms = now + SECOND_THOUGHTS_MS;
        }
        if let MailAction::AskHint { thread } = action {
            return self.ask_hint(request, mail, thread);
        }
        let workspace = self.workspace.clone();
        self.run_in_background(request, move || {
            let result = carry_out(&mail, &workspace, action.clone());
            let files_changed = matches!(result, Ok(MailAnswer::Kept { .. }));
            Ok(Outcome { files_changed, ..answered(&action, result, now) })
        });
    }
}

/// The app shows a problem where it belongs, and not at the edge of its window.
pub(super) fn answered(
    action: &MailAction,
    result: Result<MailAnswer, OsError>,
    at_ms: u64,
) -> Outcome {
    let payload = match result {
        Ok(answer) => json!({ "action": action, "answer": answer, "at_ms": at_ms }),
        Err(error) => json!({ "action": action, "problem": in_words(error), "at_ms": at_ms }),
    };
    Outcome { msg_type: MAIL_ANSWERED, payload, ..Outcome::default() }
}

/// Only the reason, as a sentence, and not what kind of error it is.
fn in_words(error: OsError) -> String {
    let reason = match error {
        OsError::Invalid(reason) | OsError::Web(reason) | OsError::File(reason) => reason,
        error => return error.to_string(),
    };
    let mut letters = reason.chars();
    letters.next().map(|first| first.to_uppercase().chain(letters).collect()).unwrap_or_default()
}

fn carry_out(
    mail: &Mail,
    workspace: &Workspace,
    action: MailAction,
) -> Result<MailAnswer, OsError> {
    match action {
        MailAction::AttachFile { draft, path } => {
            (mail.attach)(draft, workspace.file_to_send(&path)?)
        }
        MailAction::KeepFile { letter, file } => {
            let file = (mail.file)(letter, file)?;
            workspace.keep_new(DOWNLOADS, &file).map(|path| MailAnswer::Kept { path })
        }
        action => (mail.act)(action),
    }
}
