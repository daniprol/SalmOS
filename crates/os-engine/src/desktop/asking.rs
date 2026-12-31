//! The `os.` messages that give the agent work, or hold it back: `os.ask`, `os.fix`,
//! and `os.pause_agent` with `os.resume_agent`.

use os_core::{Actor, Message, OsError, tr};

use super::{FIX_PROMPT, missing};
use crate::branches::MAX_ATTEMPTS;
use crate::harness::{AgentPrompt, BY_PERSON, GoOn};
use crate::origin::asked_by;
use crate::runtime::Runtime;

/// How many files can come with a request.
const MAX_GIVEN: usize = 100;

impl Runtime {
    /// `os.ask`: asks the agent something about the window, or the agent of a build in a trial window.
    pub(super) fn ask(&mut self, message: &Message) -> Result<(), OsError> {
        let is_true = |name: &str| message.payload[name] == true && message.actor.is_owner();
        let goes_on = is_true("go_on")
            .then(|| if is_true("in_selection") { GoOn::Selected } else { GoOn::Rest });
        let prompt = message.text("prompt").or_else(|| message.text("value"));
        let prompt = prompt.or(goes_on.map(|_| tr("Go on with the rest")));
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
        // The same goes for a program of others.
        let with = message.text("with").filter(|_| message.actor.is_owner() && goes_on.is_none());
        // They came in through the box of the person, see `taking`.
        let given: Vec<String> =
            serde_json::from_value(message.payload["files"].clone()).unwrap_or_default();
        let is_there = |path: &String| message.actor.is_owner() && self.workspace.exists(path);
        let given = given.into_iter().filter(is_there).take(MAX_GIVEN).collect();
        let prompt = AgentPrompt {
            window_id: message.window_id.clone(),
            prompt,
            target,
            given,
            copies: copies.map(|copies| copies.min(MAX_ATTEMPTS)),
            with_copied: !is_guest,
            by_person: message.actor.is_owner(),
            with: with.map(String::from),
            for_guest: is_guest,
            foreign,
            goes_on,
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
            for_guest: is_guest,
            foreign: asked_by(&message.actor, tr(FIX_PROMPT)),
            ..AgentPrompt::default()
        };
        self.ask_agent(prompt, false)?;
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
