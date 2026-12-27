//! The person's agent asks the agents of others, with the tool `ask_people`. Its run waits for a while. Whoever
//! needs longer, for example because their person has to say yes, gives the agent a new run when the answer
//! comes.

use os_core::{Answer, Contact, OsError, PeerMessage, Source, Talk, TalkKind, tr_with};
use serde_json::{Value, json};

use super::{MAX_TEXT, limited};
use crate::effects::{Outcome, Request};
use crate::runtime::Runtime;

/// How long a run waits. The other computer may look for letters only once a minute, and its agent has to
/// think too.
const PATIENCE_MS: u64 = 90_000;
/// How many people one question can go to.
const MAX_PEOPLE: usize = 12;
/// How many names of files an answer can have.
const MAX_SOURCES: usize = 6;

/// A run that waits for answers.
pub(super) struct Asked {
    request: Request,
    talks: Vec<String>,
    /// Who could not be asked, and why.
    problems: Vec<Value>,
    until_ms: u64,
}

/// What stands for somebody's agent wherever the origin of a text counts.
pub(crate) fn agent_of(contact: &Contact) -> String {
    tr_with("{name}'s agent", &[("name", &contact.card.name)])
}

impl Runtime {
    /// The contacts behind handles of people and groups. The error is for a model, so it says who is there.
    pub(crate) fn people_named(&self, names: &[String]) -> Result<Vec<Contact>, OsError> {
        let mut people: Vec<Contact> = Vec::new();
        for name in names {
            let found = match self.circle.contact(name) {
                Some(contact) => vec![contact],
                None => self.circle.named(name),
            };
            if found.is_empty() {
                let known = self.people_in_words().join(", ");
                let known = if known.is_empty() { "nobody yet".into() } else { known };
                return Err(OsError::Invalid(format!(
                    "the person knows nobody called `{name}`. They know: {known}. They can add \
                     somebody in the app People"
                )));
            }
            let is_new = |it: &&Contact| people.iter().all(|known| known.card.key != it.card.key);
            let new: Vec<Contact> = found.into_iter().filter(is_new).cloned().collect();
            people.extend(new);
        }
        if people.is_empty() || people.len() > MAX_PEOPLE {
            return Err(OsError::Invalid(format!("ask 1 to {MAX_PEOPLE} people at once")));
        }
        Ok(people)
    }

    /// Whose agents the person's agent can ask, for the model. Only names, because everything else on a
    /// card is the words of others.
    pub(crate) fn people_in_words(&self) -> Vec<String> {
        let contacts = self.circle.contacts.iter().filter(|it| it.agreed);
        let contacts = contacts.map(|it| format!("@{} ({})", it.card.handle, it.card.name));
        let groups = self.circle.groups.iter().map(|group| {
            let people = self.circle.named(&group.handle);
            let people: Vec<String> =
                people.iter().map(|it| format!("@{}", it.card.handle)).collect();
            format!("@{} ({}: {})", group.handle, group.name, people.join(" "))
        });
        contacts.chain(groups).collect()
    }

    /// Whether the person wrote `@name` for everybody who gets this question.
    pub(crate) fn is_named_by_person(&self, request: &Request, people: &[String]) -> bool {
        let run = request.run().and_then(|run| self.harness.request_of(run));
        let Some(said) = run.map(|run| run.request.to_lowercase()) else { return false };
        let is_part = |it: char| it.is_ascii_alphanumeric() || it == '-';
        let mentioned: Vec<&str> = said
            .split('@')
            .skip(1)
            .filter_map(|rest| rest.split(|it| !is_part(it)).next())
            .collect();
        let is_mentioned = |name: &String| {
            let name = name.trim_start_matches('@').to_lowercase();
            // A hyphen can also belong to the sentence.
            mentioned.iter().any(|it| it.trim_end_matches('-') == name)
        };
        people.iter().all(is_mentioned)
    }

    /// The gate said yes, or the person did.
    pub(crate) fn ask_people(&mut self, request: Request, names: &[String], question: &str) {
        let people = match self.people_named(names) {
            Ok(people) => people,
            Err(error) => return self.finish(request, Err(error)),
        };
        let (mut talks, mut problems) = (Vec::new(), Vec::new());
        for contact in people {
            match self.ask_contact(&contact, question, request.run()) {
                Ok(talk) => talks.push(talk),
                Err(error) => problems.push(in_words(&contact, Err(&error.to_string()))),
            }
        }
        let until_ms = (self.clock)() + PATIENCE_MS;
        self.post.asked.push(Asked { request, talks, problems, until_ms });
        self.settle_asked();
    }

    /// Sends one question to the agent of one contact, and returns the id of the talk.
    pub(super) fn ask_contact(
        &mut self,
        contact: &Contact,
        question: &str,
        run: Option<&str>,
    ) -> Result<String, OsError> {
        let question = limited(question, MAX_TEXT);
        let before = self.circle.talks.iter().filter(|it| {
            it.with == contact.card.key && it.from_me && run.is_some() && it.run.as_deref() == run
        });
        let turn = u8::try_from(before.count() + 1).unwrap_or(u8::MAX);
        if turn > PeerMessage::MAX_TURNS {
            return Err(OsError::Invalid(format!(
                "you asked them {} times for this request. Say what you know now",
                PeerMessage::MAX_TURNS
            )));
        }
        let id = self.new_talk_id();
        let ask = PeerMessage::Ask { id: id.clone(), question: question.clone(), turn };
        self.send_to(contact, &ask, Some(&id))?;
        let what = TalkKind::Asked { question, answer: Answer::Open };
        let run = run.map(String::from);
        self.add_talk(Talk { id: id.clone(), what, run, ..self.talk_with(contact) });
        Ok(id)
    }

    pub(super) fn answered(
        &mut self,
        from: &Contact,
        talk: &str,
        text: &str,
        sources: Vec<String>,
    ) {
        let sources = sources.iter().take(MAX_SOURCES).map(|it| limited(it, 120)).collect();
        self.settle_talk(from, talk, Answer::Given { text: limited(text, MAX_TEXT), sources });
    }

    pub(super) fn has_to_wait(&mut self, from: &Contact, talk: &str) {
        self.settle_talk(from, talk, Answer::Waits);
    }

    pub(super) fn was_refused(&mut self, from: &Contact, talk: &str) {
        self.settle_talk(from, talk, Answer::Refused);
    }

    /// Only whom the person asked can answer, and only once.
    fn settle_talk(&mut self, from: &Contact, id: &str, new: Answer) {
        let is_it = |it: &Talk| it.with == from.card.key && it.from_me && it.is_open();
        let Some(talk) = self.circle.talk(id).filter(|it| is_it(it)).cloned() else { return };
        let is_over = new != Answer::Waits;
        self.change_talk(id, |talk| {
            talk.is_new = is_over && talk.run.is_none();
            if let TalkKind::Asked { answer, .. } = &mut talk.what {
                *answer = new;
            }
        });
        let is_awaited = self.post.asked.iter().any(|it| it.talks.iter().any(|it| it == id));
        if is_over && talk.run.is_some() && !is_awaited {
            self.post.late.push(id.into());
        }
    }

    /// Gives the runs that wait what has come, when nothing more comes soon.
    pub(super) fn settle_asked(&mut self) {
        let now = (self.clock)();
        let mut done = Vec::new();
        for asked in std::mem::take(&mut self.post.asked) {
            let is_open = asked.request.run().is_some_and(|run| self.harness.task(run).is_some());
            let mut talks = asked.talks.iter().filter_map(|id| self.circle.talk(id));
            let is_expected =
                |it: &Talk| it.problem.is_none() && it.answer() == Some(&Answer::Open);
            match talks.any(is_expected) && now < asked.until_ms {
                _ if !is_open => {}
                true => self.post.asked.push(asked),
                false => done.push(asked),
            }
        }
        for Asked { request, talks, problems, .. } in done {
            let talks = talks.iter().filter_map(|id| self.circle.talk(id));
            let mut answers: Vec<Value> = Vec::new();
            for talk in talks {
                let contact = self.circle.contact(&talk.with);
                answers.extend(contact.map(|contact| answer_in_words(contact, talk)));
            }
            answers.extend(problems);
            let payload = json!({ "answers": answers });
            self.finish(request, Ok(Outcome { payload, ..Outcome::default() }));
        }
    }

    /// Everybody whose words are in the answers of `ask_people`.
    pub(crate) fn foreign_in_answers(&self, output: &Value) -> Vec<Source> {
        let answers = output["answers"].as_array().into_iter().flatten();
        let answers = answers.filter(|it| it.get("answer").is_some());
        let names = answers.filter_map(|it| it["agent"].as_str());
        names.map(|name| Source::Guest { name: name.into() }).collect()
    }

    /// Whether all of these are the words of the agents that get this question. They hear nothing new then.
    pub(crate) fn is_from_people(&self, names: &[String], sources: &[Source]) -> bool {
        let people = self.people_named(names).unwrap_or_default();
        let known: Vec<String> = people.iter().map(agent_of).collect();
        sources.iter().all(|it| matches!(it, Source::Guest { name } if known.contains(name)))
    }
}

/// One entry of the result, for the model.
pub(super) fn answer_in_words(contact: &Contact, talk: &Talk) -> Value {
    match (&talk.problem, talk.answer()) {
        (Some(problem), _) => in_words(contact, Err(problem)),
        (None, Some(Answer::Given { text, sources })) => {
            let mut answer = in_words(contact, Ok(text));
            if !sources.is_empty() {
                answer["from"] = json!(sources);
            }
            answer
        }
        (None, Some(Answer::Refused)) => in_words(contact, Err("they give no answer")),
        (None, Some(Answer::Waits)) => in_words(
            contact,
            Err(
                "their person has to say yes first. You get the answer later, in a new request, so \
                 reply now with what you know",
            ),
        ),
        _ => in_words(
            contact,
            Err(
                "no answer yet. If one comes, you get it later, in a new request, so reply now with \
                 what you know",
            ),
        ),
    }
}

fn in_words(contact: &Contact, result: Result<&str, &str>) -> Value {
    let (key, text) = match result {
        Ok(answer) => ("answer", answer),
        Err(problem) => ("problem", problem),
    };
    json!({ "agent": agent_of(contact), key: text })
}
