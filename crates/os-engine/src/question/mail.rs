//! What a question about the person's mail says. The words of a letter are only ever in the detail.

use os_core::mail::{MailChange, Reply};
use os_core::{MailAction, tr, tr_with};

/// What would happen, to go after `wants to`, and more about it.
pub(super) fn mail_question(action: &MailAction) -> (String, String) {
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
        MailAction::Change { threads, change } => {
            let what = match change {
                MailChange::Read(true) => tr("mark {count} conversations as read"),
                MailChange::Read(false) => tr("mark {count} conversations as unread"),
                MailChange::Star(true) => tr("star {count} conversations"),
                MailChange::Star(false) => tr("take the star from {count} conversations"),
                MailChange::Archive => tr("archive {count} conversations"),
                MailChange::Inbox | MailChange::Move(_) => tr("move {count} conversations"),
                MailChange::Spam => tr("mark {count} conversations as spam"),
                MailChange::Trash => tr("move {count} conversations to the trash"),
                MailChange::Snooze(_) => tr("snooze {count} conversations"),
                MailChange::Delete => tr("delete {count} conversations for ever"),
            };
            (os_core::fill(what, &[("count", &threads.len())]), String::new())
        }
        MailAction::AttachFile { path, .. } => {
            (tr_with("put {path} into a draft", &[("path", path)]), String::new())
        }
        MailAction::KeepFile { .. } => {
            (tr("save a file from a letter").into(), tr("It goes to the folder Downloads.").into())
        }
        MailAction::DropDraft { .. } => (tr("throw a draft away").into(), String::new()),
        _ => (tr("change your mail").into(), String::new()),
    }
}
