//! The messages that follow from one message. They wait in a queue, so that an app is never called
//! while it is still working, and they are counted, so that apps can't keep the OS busy forever.

use os_core::{Message, OsError};

use super::{Cause, Runtime};

/// How many messages in a row can lead to each other. Two apps that keep answering each other
/// stop here.
const MAX_CHAIN: usize = 100;
/// The most messages that are handled in one go, for apps that answer one with many.
const MAX_MESSAGES: usize = 2_000;
/// How often one turn looks which parts the windows want to show. A part that opens wants nothing itself.
const MAX_LOOKS: usize = 4;

/// A message that waits for its turn.
pub(super) struct Queued {
    message: Message,
    origin: Cause,
    /// How many messages led to it, one after the other.
    depth: usize,
}

impl Runtime {
    /// Lets a message wait until the current one is handled.
    pub(crate) fn enqueue(&mut self, message: Message, origin: Cause) {
        self.queue.push_back(Queued { message, origin, depth: self.depth + 1 });
    }

    /// Makes a message happen with everything that follows from it, while another one is still
    /// being handled.
    pub(crate) fn finish_now(&mut self, message: Message) -> Result<(), OsError> {
        let depth = self.depth;
        let result = self.handle(message, Cause::Timer).and(self.empty_queue());
        self.depth = depth;
        result
    }

    /// Handles the queue until it is empty and then saves the session, so that a crash loses
    /// nothing.
    pub(crate) fn settle(&mut self) -> Result<(), OsError> {
        let result = self.empty_queue();
        result.and(self.save_session())
    }

    /// For work that nobody waits for: a problem is shown on a window instead.
    pub(crate) fn settle_and_show_errors(&mut self) {
        // An app that had to be stopped shows that on its own window already.
        let _ = self.empty_queue();
        if let Err(error) = self.save_session() {
            self.show_error("", error.to_string());
        }
    }

    /// Every problem is shown on the window that has it. The result says whether a message had
    /// to be dropped, because it was one too many.
    fn empty_queue(&mut self) -> Result<(), OsError> {
        let mut result = Ok(());
        let mut handled = 0;
        let mut looks = 0;
        loop {
            let Some(Queued { message, origin, depth }) = self.queue.pop_front() else {
                // An app can want something else each time that somebody looks at it.
                if looks == MAX_LOOKS {
                    break;
                }
                looks += 1;
                self.follow_parts();
                if self.queue.is_empty() {
                    break;
                }
                continue;
            };
            let window_id = message.window_id.clone();
            handled += 1;
            let broken_limit = if handled > MAX_MESSAGES {
                self.queue.clear();
                Some(MAX_MESSAGES)
            } else {
                (depth > MAX_CHAIN).then_some(MAX_CHAIN)
            };
            if let Some(limit) = broken_limit {
                let error = format!("stopped after {limit} messages that caused each other");
                self.set_error(&window_id, Some(error.clone()));
                result = Err(OsError::Invalid(error));
                continue;
            }
            self.depth = depth;
            if let Err(error) = self.handle(message, origin) {
                self.set_error(&window_id, Some(error.to_string()));
            }
        }
        self.depth = 0;
        self.calculate_documents();
        self.check_spelling();
        result
    }

    /// Whether a window will look at the files anyway, so that it needs no second message.
    pub(crate) fn will_refresh(&self, window_id: &str) -> bool {
        self.queue.iter().any(|Queued { message, .. }| {
            message.window_id == window_id && message.msg_type == "files_changed"
        })
    }
}
