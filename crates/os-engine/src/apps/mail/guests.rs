//! What is different when a guest uses Mail from another computer. The gate asks the person or says no, see
//! `permissions/mail.rs`, and here nothing may look as if it had happened already.

use os_core::{Command, MailAction, Message};

use super::model::Model;

impl Model {
    pub fn take_from_guest(&mut self, msg: &Message) -> Vec<Command> {
        let notice = self.notice.clone();
        self.is_guest = true;
        let commands = self.take_from_person(msg);
        self.is_guest = false;
        if commands.iter().any(is_refused) {
            self.notice = notice;
        }
        commands
    }
}

/// Only the person at this computer can do these.
fn is_refused(command: &Command) -> bool {
    use MailAction::*;
    match command {
        Command::Copy { .. } => true,
        Command::Mail { action } => {
            matches!(action, Send { .. } | AnswerInvite { .. } | Unsubscribe { .. })
        }
        _ => false,
    }
}
