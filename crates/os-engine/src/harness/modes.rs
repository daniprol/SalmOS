//! The mode of each conversation and of each run, and the sources that the person trusts there. What
//! a mode allows is in [`crate::permissions`].

use os_core::{Change, Conversation, Message, Mode, OsError, Run, Source};

use super::Harness;
use crate::desktop::DESKTOP_ID;
use crate::origin::add_all;
use crate::runtime::Runtime;
use crate::runtime::schedule::SCHEDULED;

impl Harness {
    /// The mode that a run has now. What does not belong to the work of an agent has the mode Ask,
    /// such as a timer that goes off after the run, and so does everything that nobody is there for.
    pub(crate) fn mode_of(&self, run: Option<&str>) -> Mode {
        let Some(run) = run.and_then(|id| self.run(id)) else { return Mode::Ask };
        if !run.outcome.is_open() || run.scheduled().is_some() {
            return Mode::Ask;
        }
        match (run.mode, &run.parent) {
            (Some(mode), _) => mode,
            (None, Some(parent)) => self.mode_of(Some(parent)),
            (None, None) => self.chosen(&run.conversation).map_or(Mode::Ask, |it| it.mode),
        }
    }

    /// What a run has read that is not from the person.
    pub(crate) fn foreign_of(&self, run: &str) -> Vec<Source> {
        self.run(run).map(|run| run.foreign.clone()).unwrap_or_default()
    }

    /// What the person chose for a conversation, if they did.
    fn chosen(&self, id: &str) -> Option<&Conversation> {
        self.conversations.iter().find(|known| known.id == id)
    }

    /// Whether a source is fine for the conversation of a run.
    pub(crate) fn trusts(&self, run: Option<&str>, source: &Source) -> bool {
        let request = run.and_then(|id| self.request_of(id));
        let chosen = request.and_then(|request| self.chosen(&request.conversation));
        chosen.is_some_and(|it| it.trusted.iter().any(|trusted| trusted.covers(source)))
    }
}

impl Runtime {
    /// `os.mode`, which only the person at this computer can send. `id` is a conversation, or a run
    /// that gets a mode of its own.
    pub(crate) fn change_mode(&mut self, message: &Message) -> Result<(), OsError> {
        let id = message.text("id").or_else(|| message.text("arg")).unwrap_or(DESKTOP_ID);
        let mode = message.text("mode").or_else(|| message.text("value"));
        let mode = mode.unwrap_or_default().to_lowercase();
        let mode = Mode::ALL.into_iter().find(|known| known.name().to_lowercase() == mode);
        let mode =
            mode.ok_or_else(|| OsError::Invalid("the modes are `ask`, `auto` and `yolo`".into()))?;
        if mode == Mode::Yolo && message.payload["understood"] != true {
            let problem = "YOLO begins only after the person read what it can do: send \
                           `\"understood\": true` when they did";
            return Err(OsError::Invalid(problem.into()));
        }
        let is_place = id == DESKTOP_ID || self.windows.get(id).is_some();
        let run = self.harness.run(id).filter(|_| !is_place);
        let conversation = run.map_or(id, |run| &run.conversation);
        if conversation.starts_with(SCHEDULED) {
            return Err(OsError::Invalid("a scheduled task always asks".into()));
        }
        match run {
            Some(run) if run.outcome.is_open() => {
                let id = id.to_string();
                self.change_run(&id, |run| run.mode = Some(mode));
                self.store_run(&id);
                Ok(())
            }
            Some(_) => Err(OsError::Invalid(format!("the agent `{id}` does not work any more"))),
            None if is_place || self.harness.runs.iter().any(|run| run.conversation == id) => {
                let last_event = self.last_seq();
                // Whoever wants more questions in a conversation wants them from all its agents.
                let mut runs = self.harness.runs.iter_mut();
                while let Some(run) = runs.find(|it| it.conversation == id) {
                    run.mode = run.mode.filter(|own| *own <= mode);
                }
                self.change_conversation(id, |it| {
                    if mode == Mode::Yolo && it.mode != Mode::Yolo {
                        it.yolo_from = Some(last_event);
                    }
                    it.mode = mode;
                })
            }
            None => Err(OsError::Invalid(format!("there is no conversation `{id}`"))),
        }
    }

    /// Where in the history the changes since YOLO began start. `None` when there are none, or when
    /// going back would also take back what somebody else did.
    pub(super) fn yolo_start(&self, conversation: &Conversation) -> Option<usize> {
        let last_event = conversation.yolo_from?;
        let is_ours = |change: &Change| {
            let request = change.run.as_ref().and_then(|run| self.harness.request_of(run));
            request.is_some_and(|request| request.conversation == conversation.id)
        };
        let changes = self.history.part(0..self.history.position());
        let start = changes.iter().position(|it| it.seq > last_event && is_ours(it))?;
        changes[start..].iter().all(is_ours).then_some(start)
    }

    /// Takes back everything that the agents of a conversation changed since YOLO began there.
    pub(crate) fn undo_yolo(&mut self, id: &str) -> Result<(), OsError> {
        match self.yolo_start(&self.conversation(id)) {
            Some(start) => self.travel(start),
            None => Err(OsError::Invalid(format!("there is nothing to undo for `{id}`"))),
        }
    }

    /// A run has read something. It stays with the run, and what the run writes gets a mark.
    pub(crate) fn learn(&mut self, id: &str, sources: Vec<Source>) {
        let Some(run) = self.harness.run(id) else { return };
        let mut foreign = run.foreign.clone();
        if add_all(&mut foreign, sources) {
            self.change_run(id, |run| run.foreign = foreign);
            self.store_run(id);
            // The person agreed before the agent read this, and it may want something else now.
            self.forget_grants(id);
            self.mark_reports();
        }
    }

    /// What a request brings along before the agent does anything: what the earlier runs of its
    /// conversation have read, or the run that it helps, because the model sees their words.
    pub(super) fn learn_from_others(&mut self, id: &str) {
        let Some(run) = self.harness.run(id) else { return };
        let is_seen = |it: &&Run| match &run.parent {
            Some(parent) => it.id == *parent,
            None => it.parent.is_none() && it.conversation == run.conversation,
        };
        let others = self.harness.runs.iter().filter(is_seen);
        let sources: Vec<Source> = others.flat_map(|it| it.foreign.clone()).collect();
        self.learn(id, sources);
    }

    /// The person trusts some sources in the conversation of a run, until SalmOS restarts.
    pub(crate) fn trust(&mut self, run: &str, sources: &[Source]) -> Result<(), OsError> {
        let Some(request) = self.harness.request_of(run) else { return Ok(()) };
        let new: Vec<Source> =
            sources.iter().filter(|it| !self.harness.trusts(Some(run), it)).cloned().collect();
        if new.is_empty() {
            return Ok(());
        }
        let conversation = request.conversation.clone();
        self.change_conversation(&conversation, |it| it.trusted.extend(new))
    }
}
