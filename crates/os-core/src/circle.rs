//! What one computer knows about other people: contacts, groups, and what went between them. No other computer
//! has it, and no server.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::package::Package;
use crate::people::{Card, Contact, Person};

/// Contacts who belong together, such as a team. `@trip` asks the agents of all of them. Only this computer
/// knows it: for the others, each question is from one person to another.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Group {
    /// Such as `lisbon-trip`. No contact has the same.
    pub handle: String,
    pub name: String,
    /// The keys of the cards.
    pub people: Vec<String>,
    /// What the agent may read to answer each of them, besides the folders of the contact.
    pub folders: Vec<String>,
}

/// Everybody whom the person knows, and what went between them.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Circle {
    /// The person's own card, once the server has it.
    pub me: Option<Card>,
    pub contacts: Vec<Contact>,
    pub groups: Vec<Group>,
    /// Who wants to be a contact.
    pub waiting: Vec<Card>,
    /// Oldest first.
    pub talks: Vec<Talk>,
    /// The person's own account on GitHub, as the server knows it.
    pub github: Option<String>,
    /// The server says that this account may mark apps as checked, see [`crate::checks`].
    pub can_check: bool,
    /// Those of others, by the key of the card: of contacts, and of people who want to be one.
    pub accounts: BTreeMap<String, String>,
    #[serde(skip)]
    pub sign_in: GitHubSignIn,
    /// Only for now, and not stored.
    #[serde(skip)]
    pub lookup: Lookup,
    /// Why the server can't be reached. Not stored either.
    #[serde(skip)]
    pub problem: Option<String>,
}

/// What the person looks for on the server, and who was found.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Lookup {
    pub words: String,
    /// While it looks for new words, these are still the last ones, so that a page doesn't flicker.
    pub people: Vec<Person>,
    pub is_done: bool,
}

/// How far the person is with signing in at GitHub.
#[derive(Debug, Clone, PartialEq, Default)]
pub enum GitHubSignIn {
    #[default]
    None,
    Asking,
    /// The person has to type the code at the address.
    Code {
        code: String,
        address: String,
    },
    Failed(String),
}

/// One thing that went between the person and a contact.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Talk {
    pub id: String,
    /// The `key` of the contact.
    pub with: String,
    /// Whether it began here.
    pub from_me: bool,
    pub at_ms: u64,
    pub what: TalkKind,
    /// It came from them, and the person has not seen it.
    #[serde(default)]
    pub is_new: bool,
    /// The run of the person's own agent that asked.
    #[serde(default)]
    pub run: Option<String>,
    /// Why it did not get there.
    #[serde(default)]
    pub problem: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "is", rename_all = "snake_case")]
pub enum TalkKind {
    Said {
        text: String,
    },
    /// From one agent to the other, or from the person to the other agent.
    Asked {
        question: String,
        answer: Answer,
    },
    /// See [`crate::PeerMessage::Invite`]. The link is a secret, so no window has it as a text.
    Invited {
        title: String,
        link: String,
    },
    Gave {
        package: Box<Package>,
    },
}

/// What came of a question.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(tag = "is", rename_all = "snake_case")]
pub enum Answer {
    #[default]
    Open,
    /// The person who was asked has to decide first.
    Waits,
    Given {
        text: String,
        /// The names of what it is from.
        sources: Vec<String>,
    },
    /// They, their rule or their agent said no. Nobody hears why.
    Refused,
}

impl Circle {
    /// A contact by the key of their card.
    pub fn contact(&self, key: &str) -> Option<&Contact> {
        self.contacts.iter().find(|it| it.card.key == key)
    }

    /// The contacts who said yes. Only they get something from the person.
    pub fn friends(&self) -> impl Iterator<Item = &Contact> {
        self.contacts.iter().filter(|it| it.agreed)
    }

    /// The contacts whom `@name` means: one person, or everybody in a group.
    pub fn named(&self, name: &str) -> Vec<&Contact> {
        let name = name.trim_start_matches('@').to_lowercase();
        if let Some(group) = self.groups.iter().find(|it| it.handle == name) {
            return group.people.iter().filter_map(|key| self.contact(key)).collect();
        }
        self.contacts.iter().filter(|it| it.card.handle == name).collect()
    }

    /// What the agent may read to answer this contact.
    pub fn folders_for(&self, key: &str) -> Vec<String> {
        let own = self.contact(key).into_iter().flat_map(|it| &it.folders);
        let groups = self.groups.iter().filter(|it| it.people.iter().any(|it| it == key));
        let mut folders: Vec<String> =
            own.chain(groups.flat_map(|it| &it.folders)).cloned().collect();
        folders.sort();
        folders.dedup();
        folders
    }

    pub fn group(&self, handle: &str) -> Option<&Group> {
        self.groups.iter().find(|it| it.handle == handle)
    }

    pub fn talk(&self, id: &str) -> Option<&Talk> {
        self.talks.iter().find(|it| it.id == id)
    }

    /// How many things from this contact the person has not seen.
    pub fn new_from(&self, key: &str) -> usize {
        self.talks.iter().filter(|it| it.with == key && it.is_new).count()
    }

    /// The same for everybody, with those who want to be a contact.
    pub fn news(&self) -> usize {
        self.waiting.len() + self.talks.iter().filter(|it| it.is_new).count()
    }
}

impl Talk {
    pub fn answer(&self) -> Option<&Answer> {
        match &self.what {
            TalkKind::Asked { answer, .. } => Some(answer),
            _ => None,
        }
    }

    /// Whether it is a question that nobody has answered yet.
    pub fn is_open(&self) -> bool {
        matches!(self.answer(), Some(Answer::Open | Answer::Waits))
    }
}

impl Default for TalkKind {
    fn default() -> Self {
        TalkKind::Said { text: String::new() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_group_stands_for_its_people_and_shares_its_folders() {
        let contact = |handle: &str, folder: &str| Contact {
            card: Card { handle: handle.into(), key: handle.into(), ..Card::default() },
            folders: vec![folder.into()],
            ..Contact::default()
        };
        let people = vec!["ana".to_string(), "gone".into()];
        let folders = vec!["trips".to_string(), "a".into()];
        let group = Group { handle: "trip".into(), name: "Trip".into(), people, folders };
        let contacts = vec![contact("ana", "a"), contact("ben", "b")];
        let circle = Circle { contacts, groups: vec![group], ..Circle::default() };
        let names = |name| circle.named(name).iter().map(|it| &*it.card.handle).collect::<Vec<_>>();
        assert_eq!((names("@Trip"), names("ben")), (vec!["ana"], vec!["ben"]));
        assert_eq!(circle.folders_for("ana"), ["a", "trips"]);
        assert_eq!(circle.folders_for("ben"), ["b"]);
        assert!(names("nobody").is_empty() && circle.folders_for("gone") == ["a", "trips"]);
    }
}
