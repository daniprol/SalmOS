//! An answer that came when the run that asked did not wait any more. It gives the conversation a new run, so
//! that the agent goes on where it stopped.

use os_core::{Outcome, Run, Source, TalkKind, tr_with};
use serde_json::{Value, json};

use super::asking::{agent_of, answer_in_words};
use crate::desktop::DESKTOP_ID;
use crate::harness::AgentPrompt;
use crate::runtime::Runtime;

impl Runtime {
    /// Begins as soon as nobody works in the conversation. Several answers can share a run.
    pub(super) fn go_on_with_answers(&mut self) {
        let Some(id) = self.post.late.first().cloned() else { return };
        let Some(first) = self.run_that_asked(&id).cloned() else {
            // The person finds the answer in People.
            self.post.late.remove(0);
            return self.change_talk(&id, |talk| talk.is_new = true);
        };
        if self.harness.is_at_work(&first.conversation) {
            return;
        }
        let (mut names, mut answers) = (Vec::new(), Vec::new());
        for id in std::mem::take(&mut self.post.late) {
            let asked = self.run_that_asked(&id).map(|run| &run.conversation);
            if asked != Some(&first.conversation) {
                self.post.late.push(id);
            } else if let Some((name, answer)) = self.late_answer(&id) {
                names.push(name);
                answers.push(answer);
            }
        }
        let is_there = self.windows.get(&first.window_id).is_some();
        let prompt = AgentPrompt {
            window_id: if is_there { first.window_id } else { DESKTOP_ID.into() },
            conversation: Some(first.conversation),
            prompt: tr_with("Go on: {names} answered", &[("names", &names.join(", "))]),
            background: true,
            input: Some(json!(answers).to_string()),
            foreign: names.into_iter().map(|name| Source::Guest { name }).collect(),
            ..AgentPrompt::default()
        };
        let started = self.ask_agent(prompt, false).map(drop);
        self.show_problem(started);
    }

    /// The request that a question was asked for, unless the person stopped it.
    fn run_that_asked(&self, talk: &str) -> Option<&Run> {
        let run = self.harness.request_of(self.circle.talk(talk)?.run.as_deref()?)?;
        (run.outcome != Outcome::Stopped).then_some(run)
    }

    fn late_answer(&self, id: &str) -> Option<(String, Value)> {
        let talk = self.circle.talk(id)?;
        let contact = self.circle.contact(&talk.with)?;
        let mut answer = answer_in_words(contact, talk);
        if let TalkKind::Asked { question, .. } = &talk.what {
            answer["question"] = json!(question);
        }
        Some((agent_of(contact), answer))
    }
}
