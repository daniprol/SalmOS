//! Other people who use SalmOS, and what goes between them and their agents.
//!
//! Nothing here is new to an agent: a [`PeerMessage`] is somebody else's words, so whoever reads one has a
//! mark as [`crate::Source::Guest`]. A question from a friend becomes a run in a conversation of its own.
//!
//! How it travels is in [`crate::online`]. The keys never leave the adapter that does it. What one computer
//! knows about people is in [`crate::circle`].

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

/// Somebody on the server.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Person {
    pub card: Card,
    /// Their account on GitHub, when they showed the server that it is theirs. Never from the card or a
    /// letter, because there everybody can write what they want.
    pub github: Option<String>,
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
    /// Wants to be a contact. The receiver has no answer until their person says yes. Then they say the same
    /// with `is_answer`, which nobody answers.
    Hello {
        card: Card,
        #[serde(default)]
        is_answer: bool,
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
}
