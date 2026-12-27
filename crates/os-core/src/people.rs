//! Other people who use SalmOS, and what goes between them and their agents.
//!
//! Nothing here is new to an agent: a [`PeerMessage`] is somebody else's words, so whoever reads one has a
//! mark as [`crate::Source::Guest`]. A question from a friend becomes a run in a conversation of its own.
//!
//! How it travels is in [`crate::online`]. The keys never leave the adapter that does it.
//!
//! [`Circle`] is all of it at one computer. No other computer has it, and no server.

use serde::{Deserialize, Serialize};

use crate::package::Package;

/// How others find somebody. Everybody can read it, so it has only what the person wrote for that.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Card {
    /// Such as `ana`, without the `@`. The first one who asks the server for it gets it.
    pub handle: String,
    pub name: String,
    /// What to ask this person or their agent about, in one line.
    #[serde(default)]
    pub about: String,
    /// The public key that signs everything from them, in base64. This is who they are: a handle can
    /// change, and a server could lie about it.
    pub key: String,
    /// The public key that seals what only they can open, in base64.
    pub seal_key: String,
    pub at_ms: u64,
}

/// Somebody whom the person knows. Messages from all others wait until the person says yes.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Contact {
    /// As it was when the person agreed. Another `key` with the same handle is another person.
    pub card: Card,
    pub answers: AnswerRule,
    /// The folders of the workspace that the agent may read to answer them. Without any, it can't read
    /// files for them.
    pub folders: Vec<String>,
    /// They know the person too. Until then, nothing that the person sends reaches them.
    #[serde(default)]
    pub agreed: bool,
}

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
    /// Only for now, and not stored.
    #[serde(skip)]
    pub lookup: Lookup,
    /// Why the server can't be reached. Not stored either.
    #[serde(skip)]
    pub problem: Option<String>,
}

/// What came of looking for a handle.
#[derive(Debug, Clone, PartialEq, Default)]
pub enum Lookup {
    #[default]
    None,
    Looking(String),
    Found(Card),
    Nobody(String),
}

/// One thing that went between the person and a contact.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Talk {
    pub id: String,
    /// The `key` of the contact.
    pub with: String,
    /// Whether it began here.
    pub from_me: bool,
    pub at_ms: u64,
    pub what: TalkKind,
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
    /// See [`PeerMessage::Invite`]. The link is a secret, so no window has it as a text.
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

/// What happens when somebody asks the person's agent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AnswerRule {
    Never,
    /// The agent writes an answer, and the person sends it.
    #[default]
    AskMe,
    /// The agent answers by itself, from the folders of the contact and nothing else.
    ByItself,
}

/// What one SalmOS says to another.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "is", rename_all = "snake_case")]
pub enum PeerMessage {
    /// Wants to be a contact. The receiver has no answer until their person says yes.
    Hello {
        card: Card,
    },
    /// From person to person.
    Say {
        text: String,
    },
    /// For the agent. `turn` counts the questions of one exchange, so that two agents don't talk for ever.
    Ask {
        id: String,
        question: String,
        turn: u8,
    },
    /// `sources` are the names of what the answer is from, such as `notes/plan.md`. Never their text.
    Answer {
        id: String,
        text: String,
        sources: Vec<String>,
    },
    /// The person who was asked has to decide first, so the answer can take long.
    Wait {
        id: String,
    },
    /// The person, or their rule, said no.
    Refuse {
        id: String,
    },
    /// A [`crate::Invite`]. Whoever gets it can open the window or the workspace on their own desktop.
    Invite {
        title: String,
        link: String,
    },
    Package {
        package: Box<Package>,
    },
}

impl PeerMessage {
    /// How many questions one exchange between two agents has, at most.
    pub const MAX_TURNS: u8 = 4;
}

impl Circle {
    /// A contact by the key of their card.
    pub fn contact(&self, key: &str) -> Option<&Contact> {
        self.contacts.iter().find(|it| it.card.key == key)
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
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn nobody_gets_an_answer_that_the_person_did_not_see() {
        let contact: Contact = serde_json::from_value(json!({
            "card": { "handle": "ana", "name": "Ana", "key": "k", "seal_key": "s", "at_ms": 1 },
            "answers": "ask_me", "folders": [],
        }))
        .unwrap();
        assert_eq!(contact.answers, Contact::default().answers);
        let ask = PeerMessage::Ask { id: "1".into(), question: "When?".into(), turn: 1 };
        assert_eq!(json!(ask), json!({ "is": "ask", "id": "1", "question": "When?", "turn": 1 }));
    }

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
