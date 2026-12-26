//! Chat with other people over IRC. The engine knows what the lines mean, and an adapter keeps the
//! connection: it signs in, answers the server's pings, and comes back after a break.
//!
//! Everything in [`ChatNews::Lines`] is from strangers. It is only ever shown as text, never used as
//! the name of a message or as an instruction.

use std::fmt;
use std::sync::Arc;

use serde::{Deserialize, Serialize};

/// Connects to a network, and tells `hear` what happens there from a thread of its own. It goes on
/// until the link is closed or dropped.
pub type ChatConnect = Arc<dyn Fn(Network, HearChat) -> ChatLink + Send + Sync>;
pub type HearChat = Box<dyn Fn(ChatNews) + Send>;

/// The way to one network. Never waits.
pub struct ChatLink {
    pub order: Box<dyn Fn(ChatOrder)>,
}

/// What a link can be told.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChatOrder {
    /// One line of the protocol, without the line break. The link sends them slowly enough for the
    /// server.
    Line(String),
    /// Says goodbye and closes the connection.
    Leave(String),
}

/// A server that the person uses, and who they are there. The password is not in it: it is kept
/// under [`Network::key_name`], and only the adapter reads it.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Network {
    /// Letters, digits and `-`, such as `libera`.
    pub id: String,
    pub name: String,
    pub host: String,
    pub port: u16,
    /// Encrypted, with a certificate that this computer trusts.
    pub tls: bool,
    pub nick: String,
    /// The name of the account. Empty when it is the nick.
    pub account: String,
    pub sign_in: ChatSignIn,
}

/// How a network wants to hear the password. Each has a way of its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChatSignIn {
    /// Without an account.
    #[default]
    None,
    /// While connecting, before anybody can see the person. Most networks have it.
    Sasl,
    /// A message to the service that looks after the nicks.
    NickServ,
    /// Together with the nick, as `nick:password`, on Chat Hispano.
    WithNick,
    /// A password for the server itself, such as one's own bouncer.
    Server,
}

impl Network {
    /// The name of its password among the secrets.
    pub fn key_name(&self) -> String {
        format!("chat.{}", self.id)
    }

    pub fn account(&self) -> &str {
        if self.account.is_empty() { &self.nick } else { &self.account }
    }
}

/// What happened on a network.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "news", rename_all = "snake_case")]
pub enum ChatNews {
    Connecting,
    /// The server has let the person in.
    Ready {
        /// The one that the server gave. The wanted one can be in use.
        nick: String,
        /// The abilities of the server that are switched on, by their IRCv3 names.
        abilities: Vec<String>,
    },
    /// Lines from the server, in their order. Pings are not among them.
    Lines {
        at_ms: u64,
        lines: Vec<String>,
    },
    /// The connection broke. It comes back by itself after so many seconds, or never without them.
    Lost {
        reason: String,
        again_in_s: Option<u64>,
    },
}

/// What the Chat app wants from the networks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum ChatAction {
    Connect {
        network: Network,
    },
    Leave {
        network: String,
        words: String,
    },
    /// Words that others read, in a channel or in private.
    Say {
        network: String,
        to: String,
        words: String,
        kind: SayKind,
    },
    /// Any other line of the protocol, such as `JOIN #salmos`.
    Do {
        network: String,
        line: String,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SayKind {
    #[default]
    Message,
    /// What somebody does, as in `* Ana waves`.
    Action,
    Notice,
}

/// One line of the protocol: `@tags :source COMMAND first second :the last one`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct IrcLine {
    pub tags: Vec<(String, String)>,
    /// Who it is from: `nick!user@host`, or the name of a server.
    pub source: String,
    pub command: String,
    pub params: Vec<String>,
}

impl IrcLine {
    /// Reads a line without its line break. `None` for one without a command.
    pub fn parse(line: &str) -> Option<IrcLine> {
        let mut rest = line.trim_start_matches(' ');
        let mut read = IrcLine::default();
        if let Some(tagged) = rest.strip_prefix('@') {
            let (tags, after) = tagged.split_once(' ')?;
            read.tags = tags.split(';').filter(|tag| !tag.is_empty()).map(tag).collect();
            rest = after.trim_start_matches(' ');
        }
        if let Some(from) = rest.strip_prefix(':') {
            let (source, after) = from.split_once(' ')?;
            read.source = source.into();
            rest = after.trim_start_matches(' ');
        }
        let (command, after) = rest.split_once(' ').unwrap_or((rest, ""));
        read.command = command.to_ascii_uppercase();
        rest = after.trim_start_matches(' ');
        while !rest.is_empty() {
            if let Some(last) = rest.strip_prefix(':') {
                read.params.push(last.into());
                break;
            }
            let (param, after) = rest.split_once(' ').unwrap_or((rest, ""));
            read.params.push(param.into());
            rest = after.trim_start_matches(' ');
        }
        (!read.command.is_empty()).then_some(read)
    }

    /// The nick of who it is from, or the name of the server.
    pub fn nick(&self) -> &str {
        self.source.split(['!', '@']).next().unwrap_or_default()
    }

    /// Empty when there are not so many.
    pub fn param(&self, index: usize) -> &str {
        self.params.get(index).map_or("", String::as_str)
    }

    pub fn last(&self) -> &str {
        self.params.last().map_or("", String::as_str)
    }

    pub fn tag(&self, name: &str) -> Option<&str> {
        self.tags.iter().find(|(tag, _)| tag == name).map(|(_, value)| value.as_str())
    }
}

/// A line to send. The last parameter can have spaces.
impl fmt::Display for IrcLine {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.command)?;
        for (index, param) in self.params.iter().enumerate() {
            let is_last = index + 1 == self.params.len();
            let needs_colon = param.is_empty() || param.contains(' ') || param.starts_with(':');
            write!(f, " {}{param}", if is_last && needs_colon { ":" } else { "" })?;
        }
        Ok(())
    }
}

fn tag(tag: &str) -> (String, String) {
    let (name, value) = tag.split_once('=').unwrap_or((tag, ""));
    let mut plain = String::new();
    let mut letters = value.chars();
    while let Some(letter) = letters.next() {
        plain.extend(match letter {
            '\\' => letters.next().map(|escaped| match escaped {
                ':' => ';',
                's' => ' ',
                'r' => '\r',
                'n' => '\n',
                other => other,
            }),
            letter => Some(letter),
        });
    }
    (name.into(), plain)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_is_read_into_its_parts() {
        let line =
            "@time=2026-12-26T13:30:00.000Z;note=a\\sb\\: :ana!a@host PRIVMSG  #salmos :hi : all";
        let read = IrcLine::parse(line).unwrap();
        assert_eq!((read.nick(), read.command.as_str()), ("ana", "PRIVMSG"));
        assert_eq!(read.params, ["#salmos", "hi : all"]);
        assert_eq!((read.tag("note"), read.tag("none")), (Some("a b;"), None));
        let welcome = IrcLine::parse(":irc.example 001 dani :").unwrap();
        assert_eq!(
            (welcome.nick(), welcome.params.as_slice()),
            ("irc.example", &["dani".into(), String::new()][..])
        );
        assert_eq!((welcome.param(7), welcome.last()), ("", ""));
    }

    #[test]
    fn nonsense_from_a_server_does_no_harm() {
        for line in ["", " ", "@", "@a=b", ":", ":only", ":ana ", "@a :b", "@x= :y "] {
            assert_eq!(IrcLine::parse(line), None, "{line:?}");
        }
        assert_eq!(IrcLine::parse("ping").unwrap().command, "PING");
    }

    #[test]
    fn a_line_is_written_so_that_it_reads_the_same() {
        for params in [vec!["#a", "two words"], vec!["#a", ""], vec!["#a", ":)"], vec!["#a", "b"]] {
            let params = params.into_iter().map(String::from).collect();
            let line = IrcLine { command: "TOPIC".into(), params, ..IrcLine::default() };
            assert_eq!(IrcLine::parse(&line.to_string()), Some(line));
        }
    }
}
