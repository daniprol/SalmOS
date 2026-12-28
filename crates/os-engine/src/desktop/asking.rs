//! The `os.` messages that give the agent work, or hold it back: `os.ask`, `os.fix`,
//! `os.accept_ghost`, and `os.pause_agent` with `os.resume_agent`.

use os_core::{Actor, Message, OsError, tr};

use super::{FIX_PROMPT, missing};
use crate::branches::MAX_ATTEMPTS;
use crate::harness::{AgentPrompt, BY_PERSON};
use crate::origin::asked_by;
use crate::permissions::HINT_NAME;
use crate::runtime::{Origin, Runtime};

impl Runtime {
    /// `os.ask`: asks the agent something about the window, or the agent of a build in a trial window.
    pub(super) fn ask(&mut self, message: &Message) -> Result<(), OsError> {
        let prompt = message.text("prompt").or_else(|| message.text("value"));
        let prompt = prompt.map(str::trim).filter(|prompt| !prompt.is_empty());
        let prompt = prompt.ok_or_else(|| missing("prompt"))?.to_string();
        if self.ask_about_build(message, &prompt)? {
            return Ok(());
        }
        let is_guest = matches!(message.actor, Actor::Remote(_));
        let target = message.text("target").map(String::from);
        let foreign = asked_by(&message.actor, &prompt);
        // Only the person decides about copies of their files.
        let copies = message.index("copies").filter(|_| message.actor.is_owner());
        let prompt = AgentPrompt {
            window_id: message.window_id.clone(),
            prompt,
            target,
            copies: copies.map(|copies| copies.min(MAX_ATTEMPTS)),
            with_copied: !is_guest,
            by_person: message.actor.is_owner(),
            foreign,
            ..AgentPrompt::default()
        };
        self.ask_agent(prompt, false)?;
        Ok(())
    }

    /// `os.fix`: asks the agent to repair the window's error, and removes the error.
    pub(super) fn fix(&mut self, message: &Message) -> Result<(), OsError> {
        let id = &message.window_id;
        let is_guest = matches!(message.actor, Actor::Remote(_));
        let is_trial = self.is_trial(id);
        if is_trial && !message.actor.is_owner() {
            self.refuse_trial(id)?;
        }
        let error = self.windows.find_mut(id)?.error.clone();
        let error = error.ok_or_else(|| OsError::Invalid("there is no error".into()))?;
        if is_trial {
            self.change_tried_build(id, tr(FIX_PROMPT), Some(error))?;
            self.windows.find_mut(id)?.error = None;
            return Ok(());
        }
        self.windows.find_mut(id)?.error = None;
        // It can quote the output of a program, so it is not a part of the request.
        let prompt = AgentPrompt {
            window_id: id.clone(),
            prompt: tr(FIX_PROMPT).to_string(),
            input: Some(error),
            with_copied: !is_guest,
            by_person: message.actor.is_owner(),
            foreign: asked_by(&message.actor, tr(FIX_PROMPT)),
            ..AgentPrompt::default()
        };
        self.ask_agent(prompt, false)?;
        Ok(())
    }

    /// `os.accept_ghost`: sends the message of the window's hint, the dotted button of the agent.
    pub(super) fn accept_hint(&mut self, message: &Message) -> Result<(), OsError> {
        let id = &message.window_id;
        let hint = self.windows.find_mut(id)?.hint.take();
        let hint = hint.ok_or_else(|| OsError::Invalid("there is no hint".into()))?;
        // The person saw only the label, so the message gets an agent's rights.
        let agent = Actor::Agent(HINT_NAME.into());
        let accepted = Message::new(agent, id, hint.msg_type, hint.payload);
        // The next message doesn't say who accepted, and a guest must not get this.
        if matches!(message.actor, Actor::Remote(_)) {
            self.copied = None;
        }
        self.enqueue(accepted, Origin::Action(None));
        Ok(())
    }

    /// `os.pause_agent` and `os.resume_agent`: for all agents, or for one run and its helpers.
    pub(super) fn pause_or_resume(&mut self, message: &Message) -> Result<(), OsError> {
        let pause = message.msg_type == "os.pause_agent";
        match message.text("id").or_else(|| message.text("arg")) {
            Some(run) => self.pause_run(run, pause),
            None => self.pause_agent(pause.then_some(tr(BY_PERSON))),
        }
    }
}
