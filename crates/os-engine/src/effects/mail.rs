//! The person's mail. The engine behind it is an adapter, see [`os_core::Mail`], and slow, so it works on
//! a background thread. It never sees the workspace: files go in and out here.

use std::sync::Arc;

use os_core::{Mail, MailAction, MailAnswer, OsError, tr};
use serde_json::json;

use super::{Outcome, Request, Workspace};
use crate::apps::MAIL_ID;
use crate::jobs::JobResult;
use crate::runtime::Runtime;

/// The answer to [`os_core::Command::Mail`]: `{ action, answer }`, or `{ action, problem }`.
pub(crate) const MAIL_ANSWERED: &str = "mail_answered";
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

    pub(super) fn use_mail(&mut self, request: Request, action: MailAction) {
        let Some(mail) = self.mail.clone() else {
            let error = OsError::Denied(tr("this SalmOS has no mail").into());
            return self.finish(request, Err(error));
        };
        let workspace = self.workspace.clone();
        self.run_in_background(request, move || {
            let result = carry_out(&mail, &workspace, action.clone());
            let files_changed = matches!(result, Ok(MailAnswer::Kept { .. }));
            // The app shows a problem where it belongs, and not at the edge of its window.
            let payload = match result {
                Ok(answer) => json!({ "action": action, "answer": answer }),
                Err(error) => json!({ "action": action, "problem": error.to_string() }),
            };
            Ok(Outcome { msg_type: MAIL_ANSWERED, payload, files_changed, ..Outcome::default() })
        });
    }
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
