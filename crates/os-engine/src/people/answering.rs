//! Somebody's agent asks the person something. A run of the person's agent looks for the answer. It can read
//! the folders that the person chose for this contact, and nothing else: no window, no other file, and no
//! earlier talk. So it can't tell what it never saw.
//!
//! What it writes goes through the gate as [`Command::AnswerPerson`]. The person sees it first, unless they
//! chose that the agent answers this contact by itself.

use os_core::agent::FsOp;
use os_core::{
    Actor, Answer, AnswerRule, Command, Contact, Message, OsError, Outcome, PeerMessage, Source,
    Talk, TalkKind, ToolCall, tr_with,
};
use serde_json::{Value, json};

use super::asking::agent_of;
use super::{MAX_TEXT, limited};
use crate::apps::PEOPLE_ID;
use crate::desktop::DESKTOP_ID;
use crate::effects::{Outcome as Came, Request};
use crate::harness::ToolAnswer;
use crate::harness::{AgentPrompt, Ran, agent};
use crate::history::Step;
use crate::permissions::paths::{is_hidden, is_private};
use crate::runtime::{Origin, Runtime};

/// How many questions of one contact the agent looks at in a day. Each costs the person something.
const MAX_IN_A_DAY: usize = 30;
const DAY_MS: u64 = 24 * 60 * 60 * 1000;
/// How often the model is asked for one answer.
const MAX_TURNS: usize = 10;
const MAX_ID: usize = 64;
/// Before the id of the talk, in the name of the conversation and of its window, which is none.
const CONVERSATION: &str = "answer:";

/// The talk that a conversation is about.
pub(crate) fn answer_of(conversation: &str) -> Option<&str> {
    conversation.strip_prefix(CONVERSATION)
}

impl Runtime {
    /// A question arrived.
    pub(super) fn asked_by_contact(
        &mut self,
        contact: &Contact,
        id: String,
        question: &str,
        turn: u8,
    ) {
        let is_fine = |it: char| it.is_ascii_alphanumeric() || it == '-';
        if id.is_empty() || id.len() > MAX_ID || !id.chars().all(is_fine) {
            return;
        }
        let key = &contact.card.key;
        let since = (self.clock)().saturating_sub(DAY_MS);
        let today = self.circle.talks.iter().filter(|it| {
            it.with == *key && !it.from_me && it.at_ms >= since && it.answer().is_some()
        });
        let is_refused = contact.answers == AnswerRule::Never
            || turn > PeerMessage::MAX_TURNS
            || today.count() >= MAX_IN_A_DAY;
        let question = limited(question, MAX_TEXT);
        let what = TalkKind::Asked { question: question.clone(), answer: Answer::Open };
        let talk = Talk { id: id.clone(), what, from_me: false, ..self.talk_with(contact) };
        self.add_talk(talk);
        if is_refused {
            let refused = self.refuse_answer(&id);
            return self.show_problem(refused);
        }
        if !self.has_agent() || self.circle.folders_for(key).is_empty() {
            return self.leave_answer_to_person(&id);
        }
        let conversation = format!("{CONVERSATION}{id}");
        let name = agent_of(contact);
        let prompt = AgentPrompt {
            window_id: conversation,
            prompt: tr_with("Answer {name}", &[("name", &name)]),
            background: true,
            input: Some(question),
            foreign: vec![Source::Guest { name }],
            max_turns: Some(MAX_TURNS),
            ..AgentPrompt::default()
        };
        let started = self.ask_agent(prompt, false).map(drop);
        self.show_problem(started);
    }

    /// What the agent sees when it answers: who asks, and what it may read.
    pub(crate) fn look_at_question(&self, talk: &str) -> Result<Value, OsError> {
        let contact = self.asker_of(talk)?;
        let folders = self.circle.folders_for(&contact.card.key).into_iter();
        let entries = |folder: String| {
            let listed = self.workspace.list(&folder).ok()?;
            Some((folder, listed["entries"].clone()))
        };
        let folders: serde_json::Map<String, Value> = folders.filter_map(entries).collect();
        Ok(json!({ "asked_by": agent_of(contact), "folders": folders }))
    }

    /// Runs a tool call of the agent that answers.
    pub(crate) fn run_answer_tool(
        &mut self,
        id: &str,
        talk: &str,
        call: &ToolCall,
    ) -> Result<ToolAnswer, String> {
        match call {
            ToolCall::FsOps { op: op @ (FsOp::List | FsOp::Read), path, .. } => {
                let key = self.asker_of(talk).map_err(|error| error.to_string())?.card.key.clone();
                if !self.may_read_for(&key, path) {
                    let folders = self.circle.folders_for(&key).join(", ");
                    return Err(format!(
                        "for this answer you can only read these folders: {folders}"
                    ));
                }
                let read = match op {
                    FsOp::List => self.workspace.list(path),
                    _ => self.workspace.read(path).map(|text| json!(text)),
                };
                read.map(ToolAnswer::Now).map_err(|error| error.to_string())
            }
            ToolCall::Reply { text } if !text.trim().is_empty() => {
                let sources = self.files_read_for(id);
                let (talk, text) = (talk.to_string(), limited(text, MAX_TEXT));
                let command = Command::AnswerPerson { talk: talk.clone(), text, sources };
                let window_id = format!("{CONVERSATION}{talk}");
                let Ran::Later(ticket) = self.start_command(id, &window_id, command)? else {
                    return Err("the answer did not get out".into());
                };
                if self.questions.iter().any(|it| is_about(&it.request, &talk)) {
                    self.wait_for_person(&talk);
                }
                Ok(ToolAnswer::Later(ticket))
            }
            _ => Err(
                "you answer somebody else's agent now. Use `fs_ops` to list and read files, and \
                      `reply` with the answer"
                    .into(),
            ),
        }
    }

    /// Whether something is really in a folder that the person chose for this contact, also after following
    /// links.
    fn may_read_for(&self, key: &str, path: &str) -> bool {
        let Some(real) = self.workspace.real(path) else { return false };
        let is_inside = |folder: &String| {
            let folder = self.workspace.real(folder);
            folder.is_some_and(|folder| {
                real.strip_prefix(&folder)
                    .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
            })
        };
        !self.is_secret(path) && self.circle.folders_for(key).iter().any(is_inside)
    }

    /// Whether a file or folder probably has keys or settings in it, under this name or its real one.
    pub(super) fn is_secret(&self, path: &str) -> bool {
        let real = self.workspace.real(path);
        [Some(path), real.as_deref()]
            .into_iter()
            .flatten()
            .any(|it| is_private(it) || is_hidden(it))
    }

    fn files_read_for(&mut self, id: &str) -> Vec<String> {
        let mut files = Vec::new();
        for (call, result) in self.harness.steps_of(id) {
            if let ToolCall::FsOps { op: FsOp::Read, path, .. } = call
                && result.ok
                && !files.contains(path)
            {
                files.push(path.clone());
            }
        }
        files
    }

    /// The person or the gate said yes to an answer. Without a text the person wants to write it.
    pub(crate) fn answer_person(
        &mut self,
        talk: &str,
        text: &str,
        sources: Vec<String>,
    ) -> Result<Came, OsError> {
        if !text.is_empty() {
            return self.give_answer(talk, text, sources).map(|()| Came::default());
        }
        let payload = json!({ "person": self.asker_of(talk)?.card.key });
        let first = json!({ "msg_type": "person_show", "payload": payload });
        let open = json!({ "app": PEOPLE_ID, "message": first });
        self.enqueue(Message::new(Actor::Human, DESKTOP_ID, "os.open", open), Origin::Action(None));
        Ok(Came::default())
    }

    pub(super) fn give_answer(
        &mut self,
        talk: &str,
        text: &str,
        sources: Vec<String>,
    ) -> Result<(), OsError> {
        let contact = self.asker_of(talk)?.clone();
        let (id, text) = (talk.to_string(), text.to_string());
        let answer = PeerMessage::Answer { id, text: text.clone(), sources: sources.clone() };
        self.send_to(&contact, &answer, Some(talk))?;
        self.note_answer(talk, Answer::Given { text, sources });
        Ok(())
    }

    /// Nobody hears why there is no answer.
    pub(crate) fn refuse_answer(&mut self, talk: &str) -> Result<(), OsError> {
        let contact = self.asker_of(talk)?.clone();
        self.note_answer(talk, Answer::Refused);
        self.stop_answering(talk);
        self.send_to(&contact, &PeerMessage::Refuse { id: talk.into() }, None)
    }

    /// From now on the agent answers whoever asked this by itself.
    pub(crate) fn always_answer(&mut self, talk: &str) {
        let Some(with) = self.circle.talk(talk).map(|it| it.with.clone()) else { return };
        if let Some(contact) = self.circle.contacts.iter_mut().find(|it| it.card.key == with) {
            contact.answers = AnswerRule::ByItself;
            self.save_people();
        }
    }

    /// Whether the person lets the agent answer this one by itself.
    pub(crate) fn answers_by_itself(&self, talk: &str) -> bool {
        self.asker_of(talk).is_ok_and(|it| it.answers == AnswerRule::ByItself)
    }

    /// The run is over. If it did not get to an answer, the person can write one.
    pub(crate) fn answer_ended(&mut self, talk: &str, outcome: &Outcome) {
        let is_open = self.circle.talk(talk).is_some_and(Talk::is_open);
        match outcome {
            Outcome::Stopped if is_open => {
                let refused = self.refuse_answer(talk);
                self.show_problem(refused);
            }
            _ if is_open => self.leave_answer_to_person(talk),
            // People has it from now on. Many of these must not take the place of the person's own requests.
            _ => self.forget_conversation(&format!("{CONVERSATION}{talk}")),
        }
    }

    /// The agent has no answer, so the person is asked for one, on a card in the agent box.
    pub(super) fn leave_answer_to_person(&mut self, talk: &str) {
        self.wait_for_person(talk);
        let command =
            Command::AnswerPerson { talk: talk.into(), text: String::new(), sources: Vec::new() };
        let step = Step {
            seq: self.last_seq(),
            actor: agent(),
            label: String::new(),
            why: None,
            run: Some(format!("{CONVERSATION}{talk}")),
            from_timer: false,
        };
        let request = Request {
            actor: agent(),
            window_id: DESKTOP_ID.into(),
            command,
            code_was_patched: false,
            step: Some(step),
            ticket: None,
        };
        self.ask_person(request, Vec::new(), false);
        self.version += 1;
    }

    /// Tells the other side that it takes longer.
    fn wait_for_person(&mut self, talk: &str) {
        let Ok(contact) = self.asker_of(talk).cloned() else { return };
        self.change_talk(talk, |talk| talk.is_new = true);
        self.note_answer(talk, Answer::Waits);
        let sent = self.send_to(&contact, &PeerMessage::Wait { id: talk.into() }, None);
        self.show_problem(sent);
    }

    fn note_answer(&mut self, talk: &str, new: Answer) {
        self.change_talk(talk, |talk| {
            talk.is_new &= new == Answer::Waits;
            if let TalkKind::Asked { answer, .. } = &mut talk.what {
                *answer = new;
            }
        });
    }

    /// Takes back the questions to the person about an answer, and ends the run that writes it.
    pub(super) fn stop_answering(&mut self, talk: &str) {
        self.questions.retain(|it| !is_about(&it.request, talk));
        let conversation = format!("{CONVERSATION}{talk}");
        self.stop_runs(|run| run.conversation == conversation);
    }

    pub(crate) fn asker_of(&self, talk: &str) -> Result<&Contact, OsError> {
        let asker = self.circle.talk(talk).filter(|it| !it.from_me);
        let asker = asker.and_then(|it| self.circle.contact(&it.with));
        asker.ok_or_else(|| OsError::Invalid(format!("nobody asked `{talk}`")))
    }
}

fn is_about(request: &Request, id: &str) -> bool {
    matches!(&request.command, Command::AnswerPerson { talk, .. } if talk == id)
}
