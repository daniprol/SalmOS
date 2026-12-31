//! What the person says about a work: an answer, a pause, going on, and the end.

use os_core::{Happened, MATTER, MatterState, Message, OsError};

use super::{matter_id, note};
use crate::desktop::DESKTOP_ID;
use crate::harness::AgentPrompt;
use crate::runtime::Runtime;

impl Runtime {
    /// A request in the conversation of a work begins. The person is there, so the agent may go on alone again later.
    pub(crate) fn person_joined(&mut self, conversation: &str) {
        let now = (self.clock)();
        let matter = matter_id(conversation).and_then(|id| self.matters.find(id));
        let Some(matter) = matter else { return };
        (matter.rounds, matter.state) = (0, MatterState::Working);
        note(matter, now, Happened::Answered);
        self.save_matters();
    }

    /// What the person decides about a work: `os.matter` and `os.answer_matter`.
    pub(crate) fn change_matter(&mut self, message: &Message) -> Result<(), OsError> {
        let id = message.payload.get("id");
        let id = id.and_then(|id| id.as_u64().or_else(|| id.as_str()?.parse().ok()));
        let id = id.ok_or_else(|| OsError::Invalid("the message needs `id`".into()))?;
        let unknown = || OsError::Invalid("there is no such work".into());
        let conversation = format!("{MATTER}{id}");
        let now = (self.clock)();
        self.matters.find(id).ok_or_else(unknown)?;
        if message.msg_type == "os.answer_matter" {
            let words = message.text("value").map(str::trim).filter(|words| !words.is_empty());
            let words = words.ok_or_else(|| OsError::Invalid("the answer is empty".into()))?;
            let prompt = AgentPrompt {
                window_id: DESKTOP_ID.into(),
                conversation: Some(conversation),
                prompt: words.into(),
                by_person: true,
                with_copied: true,
                ..AgentPrompt::default()
            };
            self.ask_agent(prompt, false)?;
            self.matters.find(id).ok_or_else(unknown)?.needs.clear();
            self.save_matters();
            return Ok(());
        }
        let what = message.text("do").or_else(|| message.text("arg")).unwrap_or_default();
        match what {
            "show" => return self.open_matter(id, false),
            "resume" => {
                let matter = self.matters.find(id).ok_or_else(unknown)?;
                if matter.state != MatterState::Paused {
                    return Ok(());
                }
                (matter.rounds, matter.state) = (0, MatterState::Waiting);
                matter.needs.clear();
                note(matter, now, Happened::WentOn);
                // It has nothing left to wait for, for example after a problem at the start.
                if matter.waits.is_empty() && matter.woken_by.is_empty() {
                    self.start_round(id)?;
                }
            }
            "pause" | "stop" => {
                self.stop_runs(|run| run.conversation == conversation);
                let matter = self.matters.find(id).ok_or_else(unknown)?;
                let (state, event) = match what {
                    "stop" => (MatterState::Over, Happened::Ended),
                    _ => (MatterState::Paused, Happened::Paused),
                };
                if matter.state != state {
                    matter.state = state;
                    note(matter, now, event);
                }
                if state == MatterState::Over {
                    matter.needs.clear();
                    matter.waits.clear();
                }
            }
            other => {
                let problem = format!("`do` is show, pause, resume or stop, and not `{other}`");
                return Err(OsError::Invalid(problem));
            }
        }
        self.save_matters();
        Ok(())
    }
}
