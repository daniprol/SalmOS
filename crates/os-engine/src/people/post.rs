//! The way of a letter: to the server in the background, and from there with the next look into the box.

use os_core::{
    Arrived, Card, Contact, GitHubState, GitHubStep, OsError, Outgoing, PeerMessage, Person, Talk,
    TalkKind, tr, tr_with,
};

use super::{MAX_TEXT, limited};
use crate::apps::PEOPLE_ID;
use crate::desktop::Window;
use crate::jobs::JobResult;
use crate::runtime::Runtime;

/// How often it looks for letters: while an answer is expected, while the person looks at People, and
/// otherwise. The server is small, and many computers ask it.
const SOON_MS: u64 = 3_000;
const WATCHED_MS: u64 = 15_000;
const USUAL_MS: u64 = 60_000;
/// How long an answer is expected right away.
const EXPECTED_MS: u64 = 10 * 60_000;
/// Each time that the server is not there, it waits twice as long, up to 16 times.
const MAX_FAILURES: u32 = 4;
/// How many people can wait for a yes. Anybody can ask, so there is an end.
const MAX_WAITING: usize = 20;
pub(super) const MAX_NAME: usize = 40;
pub(super) const MAX_ABOUT: usize = 200;

/// What a job about people brings back.
pub enum PeopleNews {
    Arrived(Result<Vec<Arrived>, OsError>),
    /// Whether something got to the server. `talk` is what it was about.
    Sent {
        talk: Option<String>,
        result: Result<(), OsError>,
    },
    /// Who fits the words of a search.
    Found {
        words: String,
        result: Result<Vec<Person>, OsError>,
    },
    /// The same, to see which account on GitHub the owner of this key has.
    Checked {
        key: String,
        result: Result<Vec<Person>, OsError>,
    },
    GitHub {
        step: GitHubStep,
        result: Result<GitHubState, OsError>,
    },
    /// The person's own card is on the server.
    Kept(Result<Card, OsError>),
    /// It is not there any more.
    Deleted(Result<(), OsError>),
}

impl Runtime {
    /// Part of every tick.
    pub(crate) fn look_for_post(&mut self) {
        self.settle_asked();
        self.go_on_with_answers();
        self.read_open_page();
        self.find_when_due();
        self.look_at_github();
        let Some(online) = self.online.as_ref().filter(|_| self.circle.me.is_some()) else {
            return;
        };
        let now = (self.clock)();
        let pace = self.pace(now) << self.post.failures.min(MAX_FAILURES);
        if self.post.is_fetching || now < self.post.fetched_ms + pace {
            return;
        }
        let receive = online.receive.clone();
        self.post.is_fetching = true;
        self.jobs.spawn(
            move || receive(),
            |arrived| JobResult::People(PeopleNews::Arrived(or_crash(arrived))),
        );
    }

    /// What arrives on the page in front of the person is not new.
    fn read_open_page(&mut self) {
        let is_people = |it: &&Window| it.app_id == PEOPLE_ID && it.source.is_none();
        let Some(window) = self.windows.front().filter(is_people) else { return };
        let model = window.app.state_json();
        if let Some(key) = model["at"]["person"].as_str().filter(|it| self.circle.new_from(it) > 0)
        {
            self.read_person(key);
        }
    }

    pub(super) fn read_person(&mut self, key: &str) {
        let talks = self.circle.talks.iter_mut();
        talks.filter(|it| it.with == key).for_each(|it| it.is_new = false);
        self.save_people();
    }

    fn pace(&self, now: u64) -> u64 {
        let is_expected = |it: &Talk| it.from_me && it.is_open() && now < it.at_ms + EXPECTED_MS;
        if self.circle.talks.iter().any(is_expected) {
            SOON_MS
        } else if self.is_on_screen(PEOPLE_ID) {
            WATCHED_MS
        } else {
            USUAL_MS
        }
    }

    /// Sends something to a contact who knows the person too.
    pub(super) fn send_to(
        &mut self,
        contact: &Contact,
        message: &PeerMessage,
        talk: Option<&str>,
    ) -> Result<(), OsError> {
        if !contact.agreed && !matches!(message, PeerMessage::Hello { .. }) {
            let name = &contact.card.name;
            return Err(OsError::Invalid(tr_with(
                "{name} has not said yes yet, so nothing reaches them",
                &[("name", name)],
            )));
        }
        let send = self.way_to_server()?.send.clone();
        let letter = Outgoing { to: contact.card.clone(), text: serde_json::to_string(message)? };
        let talk = talk.map(String::from);
        self.jobs.spawn(
            move || send(letter),
            |result| JobResult::People(PeopleNews::Sent { talk, result: or_crash(result) }),
        );
        Ok(())
    }

    pub(super) fn way_to_server(&self) -> Result<&os_core::Online, OsError> {
        let missing = tr("no server is chosen. Its address is in People, on the page You");
        self.online.as_ref().ok_or_else(|| OsError::Invalid(missing.into()))
    }

    pub(crate) fn take_people_news(&mut self, news: PeopleNews) {
        match news {
            PeopleNews::Arrived(result) => {
                (self.post.is_fetching, self.post.fetched_ms) = (false, (self.clock)());
                let problem = result.as_ref().err().map(OsError::to_string);
                self.post.failures = problem.as_ref().map_or(0, |_| self.post.failures + 1);
                if self.circle.problem != problem {
                    self.circle.problem = problem;
                    self.version += 1;
                }
                result.into_iter().flatten().for_each(|letter| self.open_letter(letter));
                self.settle_asked();
                self.go_on_with_answers();
            }
            PeopleNews::Sent { result: Ok(()), .. } => {}
            PeopleNews::Sent { talk: Some(talk), result: Err(error) } => {
                self.change_talk(&talk, |talk| talk.problem = Some(error.to_string()));
                self.settle_asked();
            }
            PeopleNews::Sent { talk: None, result: Err(error) } => {
                self.circle.problem = Some(error.to_string());
                self.version += 1;
            }
            PeopleNews::Found { words, result } => self.found_people_online(words, result),
            PeopleNews::Checked { key, result } => self.checked(&key, result),
            PeopleNews::GitHub { step, result } => self.github_answered(step, result),
            PeopleNews::Kept(Ok(card)) => self.remember_card(Some(card)),
            PeopleNews::Deleted(Ok(())) => self.remember_card(None),
            PeopleNews::Kept(Err(error)) | PeopleNews::Deleted(Err(error)) => {
                self.show_error(PEOPLE_ID, error.to_string());
            }
        }
    }

    /// Writes down which card of the person the server has now.
    fn remember_card(&mut self, card: Option<Card>) {
        let Card { handle, name, .. } = card.clone().unwrap_or_default();
        let online = &mut self.settings.online;
        (online.handle, online.name) = (handle, name);
        let saved = self.save_settings();
        self.circle.me = card;
        self.save_people();
        if let Err(error) = saved {
            self.show_error(PEOPLE_ID, error.to_string());
        }
    }

    /// Reads one letter. The server sends a letter again when it does not know that it arrived.
    fn open_letter(&mut self, letter: Arrived) {
        // Something that only a later version of SalmOS knows.
        let Ok(message) = serde_json::from_str::<PeerMessage>(&letter.text) else { return };
        if let PeerMessage::Hello { card, is_answer } = message {
            if card.key == letter.from {
                self.greeted(tidy(card), is_answer);
            }
            return;
        }
        // Others can only say that they want to be a contact.
        let Some(contact) = self.circle.contact(&letter.from).cloned() else { return };
        self.knows_me(&contact.card.key);
        let is_known = |id: &str| self.circle.talk(id).is_some();
        let what = match message {
            PeerMessage::Ask { id, question, turn } if !is_known(&id) => {
                return self.asked_by_contact(&contact, id, &question, turn);
            }
            PeerMessage::Answer { id, text, sources } => {
                return self.answered(&contact, &id, &text, sources);
            }
            PeerMessage::Wait { id } => return self.has_to_wait(&contact, &id),
            PeerMessage::Refuse { id } => return self.was_refused(&contact, &id),
            _ if is_known(&letter.id) => return,
            PeerMessage::Say { text } => TalkKind::Said { text: limited(&text, MAX_TEXT) },
            PeerMessage::Invite { title, link } => {
                TalkKind::Invited { title: limited(&title, MAX_NAME), link }
            }
            PeerMessage::Package { package } => TalkKind::Gave { package },
            PeerMessage::Ask { .. } | PeerMessage::Hello { .. } => return,
        };
        let talk =
            Talk { id: letter.id, what, from_me: false, is_new: true, ..self.talk_with(&contact) };
        self.add_talk(talk);
    }

    /// Somebody wants to be a contact, or says yes to that.
    fn greeted(&mut self, card: Card, is_answer: bool) {
        let mut contacts = self.circle.contacts.iter_mut();
        if let Some(contact) = contacts.find(|it| it.card.key == card.key) {
            contact.agreed = true;
            // The name stays as the person knows it, so that nobody can turn into somebody else.
            (contact.card.seal_key, contact.card.about) = (card.seal_key, card.about);
            let contact = contact.clone();
            self.save_people();
            if !is_answer {
                let sent = self.say_hello(&contact, true);
                self.show_problem(sent);
            }
            return;
        }
        let waiting = &mut self.circle.waiting;
        waiting.retain(|it| it.key != card.key);
        if !is_answer && waiting.len() < MAX_WAITING {
            let key = card.key.clone();
            waiting.push(card);
            self.save_people();
            self.check_account(&key);
        }
    }

    /// Whoever sends something knows the person.
    fn knows_me(&mut self, key: &str) {
        let mut contacts = self.circle.contacts.iter_mut();
        if let Some(contact) = contacts.find(|it| it.card.key == key && !it.agreed) {
            contact.agreed = true;
            self.save_people();
        }
    }

    pub(super) fn say_hello(&mut self, to: &Contact, is_answer: bool) -> Result<(), OsError> {
        let card = self.circle.me.clone();
        let card = card.ok_or_else(|| {
            OsError::Invalid(tr("choose a @name for yourself first, on the page You").into())
        })?;
        self.send_to(to, &PeerMessage::Hello { card, is_answer }, None)
    }
}

/// A card from elsewhere, with nothing that is too long.
pub(super) fn tidy(card: Card) -> Card {
    let handle = limited(&card.handle, MAX_NAME);
    let name = limited(&card.name, MAX_NAME);
    let name = if name.is_empty() { handle.clone() } else { name };
    Card { about: limited(&card.about, MAX_ABOUT), handle, name, ..card }
}

pub(super) fn or_crash<T>(result: Result<Result<T, OsError>, String>) -> Result<T, OsError> {
    result.unwrap_or_else(|crash| Err(OsError::Invalid(crash)))
}
