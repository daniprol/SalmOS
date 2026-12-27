//! Other people who use SalmOS, and their agents. What the person knows about them is a
//! [`Circle`](os_core::Circle), which stays on this computer.
//!
//! - [`knowing`]: the person's own card, adding people, groups, and writing to them.
//! - [`finding`]: looks for people on the server.
//! - [`github`]: the person's account on GitHub.
//! - [`post`]: takes letters to the server and looks for new ones.
//! - [`asking`]: the person's agent asks the agents of others.
//! - [`late`]: an answer that nobody waits for any more starts the agent again.
//! - [`answering`]: somebody's agent asks, and a run of the person's agent writes the answer.
//!
//! Everything from others is foreign, see [`crate::origin`]. The rules are in
//! `permissions/people.rs`: an agent asks only whom the person named, and what it answers is sent only
//! after a yes, or when the person chose that for this contact.

mod answering;
mod asking;
mod finding;
mod github;
mod knowing;
mod late;
mod post;
#[cfg(test)]
mod tests;

use std::hash::{DefaultHasher, Hash, Hasher};

use os_core::{Contact, OsError, PeerMessage, Talk, TalkKind, tr};
use serde_json::json;

pub(crate) use answering::answer_of;
use asking::Asked;
pub(crate) use asking::agent_of;
pub(crate) use knowing::group_handle;
pub use post::PeopleNews;

use crate::runtime::Runtime;

/// The name of the [`os_core::Circle`] among the store's values.
const PEOPLE: &str = "people";
/// How much of what went between the person and others is kept: with one contact, and of all packages, which
/// can be large.
const MAX_TALKS: usize = 80;
const MAX_PACKAGES: usize = 5;
/// The longest text that goes from one person or agent to the other.
const MAX_TEXT: usize = 4_000;

/// What is only important as long as SalmOS runs.
#[derive(Default)]
pub(crate) struct Post {
    is_fetching: bool,
    /// When it looked for letters the last time.
    fetched_ms: u64,
    /// How often in a row the server was not there.
    failures: u32,
    /// When it asks the server for the words of the search.
    find_ms: Option<u64>,
    /// When it looks again whether the person has typed the code at GitHub.
    github_ms: Option<u64>,
    /// The questions that a run of the person's agent waits for.
    asked: Vec<Asked>,
    /// Questions whose answer came when the run that asked did not wait any more.
    late: Vec<String>,
}

impl Runtime {
    pub(crate) fn load_people(&mut self) -> Result<(), OsError> {
        let saved = self.store.value(PEOPLE)?;
        self.circle = saved.and_then(|it| serde_json::from_value(it).ok()).unwrap_or_default();
        // The runs that wrote these answers ended with the last session.
        let is_left = |it: &&Talk| !it.from_me && it.is_open();
        let left: Vec<String> =
            self.circle.talks.iter().filter(is_left).map(|it| it.id.clone()).collect();
        left.iter().for_each(|talk| self.leave_answer_to_person(talk));
        Ok(())
    }

    fn save_people(&mut self) {
        self.version += 1;
        if let Err(error) = self.store.set_value(PEOPLE, &json!(self.circle)) {
            self.show_error("", error.to_string());
        }
    }

    /// A contact by the key of their card, or by `@handle`.
    fn contact(&self, name: &str) -> Result<Contact, OsError> {
        let by_handle = || self.circle.named(name).into_iter().next();
        let contact = self.circle.contact(name).or_else(by_handle);
        contact.cloned().ok_or_else(|| OsError::Invalid(tr("you don't know this person").into()))
    }

    /// Sends a contact something that is not a question, such as an invitation, and remembers it.
    /// `person` is the key of their card, or `@handle`.
    pub(crate) fn tell_person(
        &mut self,
        person: &str,
        message: PeerMessage,
    ) -> Result<(), OsError> {
        let contact = self.contact(person)?;
        let what = match message.clone() {
            PeerMessage::Say { text } => TalkKind::Said { text },
            PeerMessage::Invite { title, link } => TalkKind::Invited { title, link },
            PeerMessage::Package { package } => TalkKind::Gave { package },
            _ => return Err(OsError::Invalid("this is not for a person".into())),
        };
        let talk = Talk { id: self.new_talk_id(), what, ..self.talk_with(&contact) };
        self.send_to(&contact, &message, Some(&talk.id))?;
        self.add_talk(talk);
        Ok(())
    }

    /// Something that begins here, now.
    fn talk_with(&self, contact: &Contact) -> Talk {
        let (with, at_ms) = (contact.card.key.clone(), (self.clock)());
        Talk { with, at_ms, from_me: true, ..Talk::default() }
    }

    /// An id that no other computer uses either.
    fn new_talk_id(&mut self) -> String {
        let mut hasher = DefaultHasher::new();
        let me = self.circle.me.as_ref().map(|card| &card.key);
        (me, (self.clock)(), self.last_seq()).hash(&mut hasher);
        self.next_id().hash(&mut hasher);
        format!("{:016x}", hasher.finish())
    }

    fn add_talk(&mut self, talk: Talk) {
        let talks = &mut self.circle.talks;
        let with = talk.with.clone();
        talks.push(talk);
        if talks.iter().filter(|it| it.with == with).count() > MAX_TALKS
            && let Some(oldest) = talks.iter().position(|it| it.with == with && !it.is_open())
        {
            talks.remove(oldest);
        }
        let is_package = |it: &Talk| matches!(it.what, TalkKind::Gave { .. });
        if talks.iter().filter(|it| is_package(it)).count() > MAX_PACKAGES
            && let Some(oldest) = talks.iter().position(is_package)
        {
            talks.remove(oldest);
        }
        self.save_people();
    }

    fn change_talk(&mut self, id: &str, change: impl FnOnce(&mut Talk)) {
        if let Some(talk) = self.circle.talks.iter_mut().find(|it| it.id == id) {
            change(talk);
            self.save_people();
        }
    }
}

/// A text from or for somebody else, not longer than what fits.
fn limited(text: &str, max: usize) -> String {
    text.trim().chars().take(max).collect()
}
