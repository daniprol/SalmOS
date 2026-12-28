//! Tier 2: looks at what a person does in an app, here or on another computer, and may offer a
//! suggestion.
//!
//! It is never in the way. It looks only when nothing else is going on, not at every keystroke,
//! and the most it can do is a dotted button. Also when the small model wants to wake the large
//! one, the person gets a button with that request: an agent that starts to change windows
//! unasked would take the control away from the person, and spend their money.

use os_core::language::spoken;
use os_core::{Actor, BouncerDecision, Capability, EventRecord, OsError, tr};
use serde_json::{Value, json};

use super::connection::SharedBrain;
use super::cut;
use crate::desktop::Hint;
use crate::history::{TYPING_PAUSE_MS, is_typing};
use crate::jobs::JobResult;
use crate::runtime::{COPIED, Runtime};

const MAX_LABEL: usize = 40;

impl Runtime {
    /// Remembers what a person just did in an app, or that they copied something. Only the latest counts, so ten quick clicks
    /// are one question to the model.
    pub(crate) fn notice(&mut self, event: &EventRecord) {
        let app = self.windows.get(&event.message.window_id).map(|window| &window.app);
        // The apps that control the desktop belong to the OS, and there is nothing to suggest.
        let is_system = |capabilities: Vec<Capability>| capabilities.contains(&Capability::Desktop);
        if self.harness.brain.is_none()
            || !self.harness.ambient
            || !self.settings.suggestions
            || matches!(event.message.actor, Actor::Agent(_))
            || (event.message.actor == Actor::System && event.message.msg_type != COPIED)
            || app.is_none_or(|app| is_system(app.capabilities()))
        {
            return;
        }
        let pause = if is_typing(&event.message) { TYPING_PAUSE_MS } else { 0 };
        self.harness.noticed = Some((event.at_ms + pause, event.clone()));
    }

    /// Asks the small model about the latest event once the person paused, and when no job is
    /// running: the state should include the results, and the brain may be busy with a task.
    pub(super) fn look_at_noticed(&mut self) {
        if !self.harness.tasks.is_empty() || self.harness.paused.is_some() {
            self.harness.noticed = None;
        }
        if self.jobs.pending() > self.looks() {
            return;
        }
        if self.harness.noticed.is_some() && self.check_budget().is_err() {
            self.harness.noticed = None;
        }
        let (now, brain) = ((self.clock)(), self.harness.brain.clone());
        let Some((_, event)) = self.harness.noticed.take_if(|(due_ms, _)| *due_ms <= now) else {
            return;
        };
        if self.private_in(&event.message.window_id).is_some() {
            return;
        }
        let (Some(brain), Ok(look)) = (brain, self.look_at(&event.message.window_id)) else {
            return;
        };
        let mut state = json!({ "model": look.state, "messages": look.messages });
        if !look.fields.is_empty() {
            state["fields"] = json!(look.fields);
        }
        if !spoken().is_default() {
            state["language"] = json!(format!("{:?}", spoken()));
        }
        if event.message.msg_type == COPIED {
            let Some(copied) = self.copied_text() else { return };
            state["copied"] = json!(copied);
        }
        let (agent, window_id) = (self.harness.brain_number, event.message.window_id.clone());
        self.jobs.spawn(
            move || brain.call(|brain| (brain.classify_event(&event, &state), brain.take_usage())),
            move |answer| {
                let (decision, usage) =
                    answer.unwrap_or_else(|crash| (Err(OsError::Brain(crash)), Vec::new()));
                JobResult::Decision { agent, window_id, decision, usage }
            },
        );
    }

    /// The brain for a suggestion about a new letter and its number, when the person wants these and can
    /// pay for them.
    pub(crate) fn brain_for_mail(&mut self) -> Option<(u64, SharedBrain)> {
        let is_wanted = self.settings.mail_hints && self.check_budget().is_ok();
        let brain = self.harness.brain.clone().filter(|_| is_wanted)?;
        Some((self.harness.brain_number, brain))
    }

    /// Remembers whether the small model of this brain could answer, for the settings. A note says it only
    /// once, because the next click would fail in the same way.
    pub(crate) fn note_suggestion(
        &mut self,
        agent: u64,
        window_id: &str,
        problem: Option<&OsError>,
    ) {
        let harness = &mut self.harness;
        if agent != harness.brain_number {
            return;
        }
        let problem = problem.map(|problem| match problem {
            OsError::Brain(why) => why.clone(),
            other => other.to_string(),
        });
        if problem != harness.suggestion_problem {
            harness.suggestion_problem = problem.clone();
            self.version += 1;
        }
        if problem.is_some() && !std::mem::replace(&mut self.harness.told_problem, true) {
            let text = tr("The small model gave no answer. The page Agent in Settings says why.");
            // The window can be gone by now, and then the settings are enough.
            let _ = self.notify(window_id, tr("No suggestions at the moment"), text);
        }
    }

    /// Shows what the small model suggests, unless the person already went on.
    pub(crate) fn take_decision(&mut self, window_id: &str, decision: BouncerDecision) {
        let went_on = self.harness.noticed.is_some() || !self.harness.tasks.is_empty();
        let Some(window) = self.windows.get(window_id).filter(|_| !went_on) else { return };
        let (label, msg_type, payload) = match decision {
            BouncerDecision::Ignore => return,
            BouncerDecision::ShowGhostHint { label, msg_type, payload } => {
                (label, msg_type, payload)
            }
            BouncerDecision::WakeLlm { prompt } => {
                (prompt.clone(), "os.ask".into(), json!({ "prompt": prompt }))
            }
        };
        let understood = match msg_type.as_str() {
            "os.ask" => payload["prompt"].as_str().is_some_and(|prompt| !prompt.trim().is_empty()),
            _ => window.app.available_messages().contains(&msg_type),
        };
        if understood && !label.trim().is_empty() {
            let payload = if payload == Value::Null { json!({}) } else { payload };
            let label = cut(&label, MAX_LABEL);
            self.set_hint(window_id, Some(Hint { label, msg_type, payload }));
        }
    }
}
