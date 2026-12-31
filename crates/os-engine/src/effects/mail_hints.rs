//! The next step for a letter, as the small model sees it. Only when the person switched that on in the
//! settings, because the text of the letter goes to the company of the model and costs something.
//!
//! The model chooses from a fixed list, and the app has its own words for each. So whoever wrote the
//! letter can't put a text on a button, and the worst they reach is a silly suggestion.

use os_core::mail::{HintAction, Letter, plain_text};
use os_core::{Brain, Mail, MailAction, MailAnswer, OsError, Quick, tr};
use serde_json::json;

use super::mail::answered;
use super::{Outcome, Request};
use crate::jobs::JobResult;
use crate::runtime::Runtime;

/// How much of a letter the model reads.
const MAX_CHARS: usize = 3000;
/// Their names are in `harness/ideas_prompt.md`.
const STEPS: [(&str, HintAction); 5] = [
    ("reply", HintAction::Reply),
    ("archive", HintAction::Archive),
    ("star", HintAction::Star),
    ("snooze_until_tomorrow", HintAction::Snooze),
    ("unsubscribe", HintAction::Unsubscribe),
];

impl Runtime {
    /// Does [`MailAction::AskHint`].
    pub(super) fn ask_hint(&mut self, request: Request, mail: Mail, thread: i64) {
        let Some((agent, brain)) = self.brain_for_mail() else {
            let error = OsError::Denied(tr("suggestions for mail are switched off").into());
            let outcome = answered(&MailAction::AskHint { thread }, Err(error), (self.clock)());
            return self.finish(request, Ok(outcome));
        };
        let (now, window_id) = ((self.clock)(), request.window_id.clone());
        let report = self.jobs.reporter();
        self.run_in_background(request, move || {
            let ask = |letter: &Letter| {
                let ask = |brain: &mut dyn Brain| (ask(brain, letter), brain.take_usage());
                let (action, usage) = brain.call(ask);
                let problem = action.as_ref().err().cloned();
                report(JobResult::LetterRead { agent, window_id, problem, usage });
                action.ok().flatten()
            };
            let result = find(&mail, thread).and_then(|letter| {
                let action = letter.as_ref().and_then(ask);
                (mail.act)(MailAction::KeepHint { thread, action })
            });
            Ok::<Outcome, _>(answered(&MailAction::AskHint { thread }, result, now))
        });
    }
}

/// The latest letter of a conversation.
fn find(mail: &Mail, thread: i64) -> Result<Option<Letter>, OsError> {
    Ok(match (mail.act)(MailAction::Open { thread })? {
        MailAnswer::Thread { mut letters, .. } => letters.pop(),
        _ => None,
    })
}

fn ask(brain: &mut dyn Brain, letter: &Letter) -> Result<Option<HintAction>, OsError> {
    let state = json!({
        "model": {
            "from": letter.from,
            "subject": letter.subject,
            "text": plain_text(&letter.parts, MAX_CHARS),
            "is_mailing_list": letter.unsubscribe.is_some(),
        },
        "messages": STEPS.map(|(name, _)| name),
    });
    let ideas = brain.quick(Quick::Letter, &state, &[])?.ideas();
    let step = |name: &str| STEPS.iter().find(|(known, _)| *known == name).map(|(_, step)| *step);
    Ok(ideas.first().and_then(|idea| step(&idea.msg_type)))
}
