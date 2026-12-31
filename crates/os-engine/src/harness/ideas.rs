//! Ideas for what to do next, when the person asks for them with `os.suggest`.
//!
//! Nothing looks at what the person does by itself. They press a key, one model gets one question about the
//! window in front or what is selected in it, and the agent box shows what it says. Choosing one sends a
//! message to the window or gives the agent the request, and nothing happens before that.

use os_core::language::spoken;
use os_core::{
    Actor, Idea, Ideas, IdeasState, Message, OfferedIdea, OsError, Quick, QuickAnswer, Usage, tr,
};
use serde_json::json;

use super::conversation::cut_line;
use super::{AgentPrompt, cut};
use crate::desktop::{DESKTOP_ID, missing};
use crate::jobs::JobResult;
use crate::origin::asked_by;
use crate::permissions::HINT_NAME;
use crate::runtime::{Cause, Runtime};

/// How many a person can compare at a glance.
const MOST: usize = 3;
const MAX_LABEL: usize = 40;
/// How much of what is selected the model and the agent get.
const MAX_SELECTED: usize = 8000;

/// The latest time that the person asked.
pub(super) struct Asked {
    /// Grows each time, so that nobody takes a late answer for one to this question.
    number: u64,
    window_id: String,
    selected: Option<String>,
    /// What they saw and did not choose. Asking again is asking for something else.
    seen: Vec<String>,
    state: State,
}

enum State {
    Looking,
    Found(Vec<Idea>),
    Failed(String),
}

impl Runtime {
    /// `os.suggest`: asks for ideas for the window, or for what the person selected in it.
    pub(crate) fn suggest(&mut self, message: &Message) -> Result<(), OsError> {
        let window_id = message.window_id.clone();
        if window_id != DESKTOP_ID {
            self.windows.find_mut(&window_id)?;
        }
        let selected = message.text("selected").filter(|text| !text.trim().is_empty());
        let selected = selected.map(|text| cut(text, MAX_SELECTED));
        let is_same = |it: &Asked| it.window_id == window_id && it.selected == selected;
        let mut seen = Vec::new();
        if let Some(last) = self.harness.ideas.take_if(|it| is_same(it)) {
            seen = last.seen;
            match last.state {
                State::Looking => {
                    self.harness.ideas = Some(Asked { seen, state: State::Looking, ..last });
                    return Ok(());
                }
                State::Found(ideas) => seen.extend(ideas.into_iter().map(|idea| idea.label)),
                State::Failed(_) => {}
            }
        }
        self.harness.asked += 1;
        let state = match self.look_for_ideas(&window_id, selected.as_deref(), &seen) {
            Ok(()) => State::Looking,
            Err(why) => State::Failed(why),
        };
        let number = self.harness.asked;
        self.harness.ideas = Some(Asked { number, window_id, selected, seen, state });
        self.version += 1;
        Ok(())
    }

    /// Asks the model in the background. The error says to the person why that can't be.
    fn look_for_ideas(
        &mut self,
        window_id: &str,
        selected: Option<&str>,
        seen: &[String],
    ) -> Result<(), String> {
        if let Some(why) = &self.harness.paused {
            return Err(why.clone());
        }
        self.check_budget()?;
        if self.is_trial(window_id) {
            return Err(tr("There are no ideas for an app that you only try").into());
        }
        if self.private_in(window_id).is_some() {
            return Err(tr("This window shows something private, so no model looks at it").into());
        }
        let brain = self.harness.free_brain().ok_or_else(|| tr("No agent is connected"))?;
        let look = self.look_at(window_id).map_err(|error| error.to_string())?;
        let mut state = json!({
            "window": window_id,
            "model": look.state,
            "widgets": look.widgets,
            "messages": if window_id == DESKTOP_ID { Vec::new() } else { look.messages },
        });
        if !look.fields.is_empty() {
            state["fields"] = json!(look.fields);
        }
        let texts = [("selected", selected), ("copied", self.copied_text())];
        for (name, text) in texts {
            if let Some(text) = text {
                state[name] = json!(text);
            }
        }
        if !self.settings.about_you.trim().is_empty() {
            state["about_person"] = json!(self.about_person());
        }
        if !seen.is_empty() {
            state["seen"] = json!(seen);
        }
        if !spoken().is_default() {
            state["language"] = json!(format!("{:?}", spoken()));
        }
        let (number, window_id) = (self.harness.asked, window_id.to_string());
        self.jobs.spawn(
            move || {
                let ask = |brain: &mut dyn os_core::Brain| {
                    (
                        brain.quick(Quick::Window, &state, &[]).map(QuickAnswer::ideas),
                        brain.take_usage(),
                    )
                };
                brain.call(ask)
            },
            move |answer| {
                let (ideas, usage) =
                    answer.unwrap_or_else(|crash| (Err(OsError::Brain(crash)), Vec::new()));
                JobResult::Ideas { number, window_id, ideas, usage }
            },
        );
        Ok(())
    }

    /// Takes in what the model said. What it cost counts, also when nobody waits for it any more.
    pub(crate) fn take_ideas(
        &mut self,
        number: u64,
        window_id: &str,
        ideas: Result<Vec<Idea>, OsError>,
        usage: Vec<Usage>,
    ) {
        self.note_costs(window_id, None, usage);
        let understood = self.app(window_id).map(|app| app.available_messages());
        let understood = understood.unwrap_or_default();
        let is_possible = |idea: &Idea| match idea.msg_type.as_str() {
            "os.ask" => idea.request().is_some(),
            other => !other.starts_with("os.") && understood.iter().any(|known| known == other),
        };
        let Some(asked) = self.harness.ideas.as_mut().filter(|it| it.number == number) else {
            return;
        };
        asked.state = match ideas {
            Ok(ideas) => State::Found(ideas.into_iter().filter(is_possible).take(MOST).collect()),
            Err(OsError::Brain(why)) => State::Failed(why),
            Err(error) => State::Failed(error.to_string()),
        };
        self.version += 1;
    }

    /// `os.accept_idea`: does what the idea says. The person saw only a few words of it, and what is in the
    /// window may have put them there, so it gets the rights of an agent.
    pub(crate) fn accept_idea(&mut self, message: &Message) -> Result<(), OsError> {
        let index = message.index("index").or_else(|| message.index("arg"));
        let index = index.ok_or_else(|| missing("index"))?;
        let id = &message.window_id;
        let has_it = |asked: &mut Asked| {
            let State::Found(ideas) = &asked.state else { return false };
            asked.window_id == *id && index < ideas.len()
        };
        let Some(Asked { selected, state: State::Found(mut ideas), .. }) =
            self.harness.ideas.take_if(has_it)
        else {
            return Err(OsError::Invalid("there is no such idea".into()));
        };
        let idea = ideas.swap_remove(index);
        let agent = Actor::Agent(HINT_NAME.into());
        let Some(request) = idea.request() else {
            let accepted = Message::new(agent, id, idea.msg_type, idea.payload);
            self.enqueue(accepted, Cause::Action(None));
            return Ok(());
        };
        let prompt = AgentPrompt {
            window_id: id.clone(),
            prompt: request.into(),
            input: selected,
            with_copied: true,
            foreign: asked_by(&agent, request),
            ..AgentPrompt::default()
        };
        self.ask_agent(prompt, false)?;
        Ok(())
    }

    /// As if the model had this idea, for tests about what happens then.
    #[cfg(test)]
    pub(crate) fn offer_idea(
        &mut self,
        window_id: &str,
        msg_type: &str,
        payload: serde_json::Value,
    ) {
        let idea = Idea { label: "Nice".into(), msg_type: msg_type.into(), payload };
        self.harness.ideas = Some(Asked {
            number: self.harness.asked,
            window_id: window_id.into(),
            selected: None,
            seen: Vec::new(),
            state: State::Found(vec![idea]),
        });
    }

    /// The window is not any more what the ideas were about.
    pub(crate) fn forget_ideas(&mut self, window_id: &str) {
        if self.harness.ideas.take_if(|asked| asked.window_id == window_id).is_some() {
            self.version += 1;
        }
    }

    /// The ideas as the agent box shows them.
    pub(super) fn ideas_now(&self) -> Option<Ideas> {
        let asked = self.harness.ideas.as_ref()?;
        let offered = |idea: &Idea| OfferedIdea {
            label: cut_line(&idea.label, MAX_LABEL),
            request: idea.request().unwrap_or_default().into(),
        };
        Some(Ideas {
            window_id: asked.window_id.clone(),
            for_selection: asked.selected.is_some(),
            state: match &asked.state {
                State::Looking => IdeasState::Looking,
                State::Found(ideas) => IdeasState::Found(ideas.iter().map(offered).collect()),
                State::Failed(why) => IdeasState::Failed(why.clone()),
            },
        })
    }
}
