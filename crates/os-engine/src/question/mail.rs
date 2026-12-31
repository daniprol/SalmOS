//! What a question about the person's mail says. The words of a letter are only ever in the detail.

use os_core::mail::{MailChange, Reply};
use os_core::{MailAction, tr, tr_with};

/// What would happen, to go after `wants to`, and more about it. `is_private` is about the file.
pub(super) fn mail_question(action: &MailAction, is_private: bool) -> (String, String) {
    match action {
        MailAction::Send { draft, .. } => {
            let files = draft.files.iter().map(|file| file.name.as_str()).collect::<Vec<_>>();
            let lines = [
                (tr("To"), draft.to.as_str()),
                (tr("Cc"), &draft.cc),
                (tr("Bcc"), &draft.bcc),
                (tr("Subject"), &draft.subject),
                (tr("Files"), &files.join(", ")),
            ];
            let lines = lines.iter().filter(|(_, text)| !text.is_empty());
            let head: Vec<String> = lines.map(|(name, text)| format!("{name}: {text}")).collect();
            (tr("send a letter").into(), format!("{}\n\n{}", head.join("\n"), draft.body))
        }
        MailAction::AnswerInvite { reply, .. } => {
            let answer = match reply {
                Reply::Yes => tr("Yes"),
                Reply::Maybe => tr("Maybe"),
                Reply::No => tr("No"),
            };
            (tr("answer an invitation").into(), answer.into())
        }
        MailAction::Change { change, names, .. } => {
            let what = match change {
                MailChange::Read(true) => tr("mark mail as read"),
                MailChange::Read(false) => tr("mark mail as unread"),
                MailChange::Star(true) => tr("add a star to mail"),
                MailChange::Star(false) => tr("take the star from mail"),
                MailChange::Archive => tr("archive mail"),
                MailChange::Inbox | MailChange::Move(_) => tr("move mail"),
                MailChange::Spam => tr("mark mail as spam"),
                MailChange::Trash => tr("move mail to the trash"),
                MailChange::Snooze(_) => tr("snooze mail"),
                MailChange::StopWaiting => tr("change your mail"),
                MailChange::Delete => tr("delete mail for ever"),
            };
            (what.into(), names.join("\n"))
        }
        MailAction::AttachFile { path, .. } => {
            let detail = if is_private {
                tr("Its name looks private. Whoever gets the letter could read what is in it.")
            } else {
                ""
            };
            (tr_with("put {path} into a draft", &[("path", path)]), detail.into())
        }
        MailAction::KeepFile { .. } => {
            (tr("save a file from a letter").into(), tr("It goes to the folder Downloads.").into())
        }
        MailAction::DropDraft { .. } => (tr("throw a draft away").into(), String::new()),
        _ => (tr("change your mail").into(), String::new()),
    }
}
