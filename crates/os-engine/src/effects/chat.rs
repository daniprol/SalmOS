//! Chat networks, see [`os_core::ChatConnect`]. A connection belongs to the window that asked for it,
//! and ends with it. What strangers write there comes to the app as news.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use os_core::{
    Actor, ChatAction, ChatConnect, ChatLink, ChatNews, ChatOrder, Command, IrcLine, Message,
    Network, OsError, SayKind, tr,
};
use serde_json::json;

use super::{Outcome, Request};
use crate::apps::CHAT_ID;
use crate::jobs::JobResult;
use crate::runtime::{Origin, Runtime};

/// The answer to [`ChatAction::Say`], with the lines as others read them.
pub(crate) const CHAT_SAID: &str = "chat_said";
/// Told to an app that wants it when its window opens, also after a start of SalmOS.
pub(crate) const OPENED: &str = "opened";
/// Before everything that an agent says. The same in all languages, because nobody knows which one the
/// others speak.
const AI_MARK: &str = "[AI] ";
/// How many bytes of a line are for the words and the name of the channel. The protocol has 512, and
/// the server puts the name and the address of the person before them.
const WORDS_AND_TARGET: usize = 400;
/// A longer text is not for a chat, and many servers would throw the person out.
const MAX_LINES: usize = 10;

/// The connections that are open now.
pub(crate) struct Chats {
    /// `None` when this SalmOS can't chat.
    way: Option<ChatConnect>,
    /// By the id of the network.
    open: BTreeMap<String, Open>,
}

struct Open {
    window_id: String,
    link: ChatLink,
    /// What a closed connection still says is about the past.
    is_heard: Arc<AtomicBool>,
}

impl Open {
    fn close(self, words: String) {
        self.is_heard.store(false, Ordering::Relaxed);
        (self.link.order)(ChatOrder::Leave(words));
    }
}

impl Chats {
    pub fn new(way: Option<ChatConnect>) -> Chats {
        Chats { way, open: BTreeMap::new() }
    }

    fn line(&self, network: &str, line: IrcLine) -> Result<(), OsError> {
        let open = self.open.get(network).ok_or_else(|| {
            OsError::Invalid(tr("there is no connection to this network now").into())
        })?;
        (open.link.order)(ChatOrder::Line(line.to_string()));
        Ok(())
    }

    /// Whether it could happen now, so that nobody is asked in vain.
    pub fn check(&self, command: &Command) -> Result<(), OsError> {
        let Command::Chat { action } = command else { return Ok(()) };
        let network = match action {
            ChatAction::Connect { network } => return self.check_network(network),
            ChatAction::Leave { .. } => return Ok(()),
            ChatAction::Say { network, to, words, .. } => {
                pieces(to, words)?;
                network
            }
            ChatAction::Do { network, line } => {
                order(line)?;
                network
            }
        };
        match self.open.contains_key(network) {
            true => Ok(()),
            false => Err(OsError::Invalid(tr("there is no connection to this network now").into())),
        }
    }

    fn check_network(&self, network: &Network) -> Result<(), OsError> {
        if self.way.is_none() {
            return Err(OsError::Denied(tr("this SalmOS can't reach chat networks").into()));
        }
        let is_plain = |it: char| it.is_ascii_alphanumeric() || it == '-';
        if network.id.is_empty() || !network.id.chars().all(is_plain) {
            return Err(OsError::Invalid("the id of a network is letters, digits and `-`".into()));
        }
        for text in [&network.host, &network.nick, network.account()] {
            if text.is_empty() || text.contains(|it: char| it.is_whitespace() || it.is_control()) {
                let text = tr("a network needs a server and a nick, both without spaces");
                return Err(OsError::Invalid(text.into()));
            }
        }
        Ok(())
    }
}

impl Runtime {
    pub(super) fn chat(
        &mut self,
        request: &Request,
        action: ChatAction,
    ) -> Result<Outcome, OsError> {
        self.chats.check(&request.command)?;
        match action {
            ChatAction::Connect { network } => self.connect_chat(&request.window_id, network),
            ChatAction::Leave { network, words } => {
                if let Some(open) = self.chats.open.remove(&network) {
                    open.close(without_controls(&words));
                }
            }
            ChatAction::Do { network, line } => self.chats.line(&network, order(&line)?)?,
            ChatAction::Say { network, to, words, kind } => {
                let lines = pieces(&to, &words)?;
                for words in &lines {
                    self.chats.line(&network, spoken_line(&to, words, kind))?;
                }
                let by_agent = is_by_agent(request);
                return Ok(Outcome {
                    msg_type: CHAT_SAID,
                    payload: json!({
                        "network": network, "to": to, "kind": kind, "lines": lines, "by_agent": by_agent,
                        "at_ms": (self.clock)()
                    }),
                    ..Outcome::default()
                });
            }
        }
        Ok(Outcome::default())
    }

    fn connect_chat(&mut self, window_id: &str, network: Network) {
        let Some(way) = self.chats.way.clone() else { return };
        let id = network.id.clone();
        if let Some(old) = self.chats.open.remove(&id) {
            old.close(String::new());
        }
        let is_heard = Arc::new(AtomicBool::new(true));
        let (report, name, may_speak) = (self.jobs.reporter(), id.clone(), is_heard.clone());
        let hear = move |news: ChatNews| {
            let mut payload = json!(news);
            payload["network"] = json!(name);
            if may_speak.load(Ordering::Relaxed) {
                report(JobResult::News { app: CHAT_ID, payload });
            }
        };
        let link = way(network, Box::new(hear));
        self.chats.open.insert(id, Open { window_id: window_id.into(), link, is_heard });
    }

    /// A window was closed. Its app would not hear the networks any more.
    pub(crate) fn close_chats(&mut self, window_id: &str) {
        let open = std::mem::take(&mut self.chats.open);
        for (id, open) in open {
            if open.window_id == window_id {
                open.close(String::new());
            } else {
                self.chats.open.insert(id, open);
            }
        }
    }

    /// Tells the apps of the last session that they are open again.
    pub(crate) fn announce_opened(&mut self) {
        let ids: Vec<String> = self.windows.iter().map(|window| window.id.clone()).collect();
        for id in ids {
            self.announce_opened_window(&id);
        }
    }

    pub(crate) fn announce_opened_window(&mut self, id: &str) {
        if self.windows.get(id).is_some_and(|window| window.wants(OPENED)) {
            let opened = Message::new(Actor::System, id, OPENED, json!({}));
            self.enqueue(opened, Origin::PartOf(None));
        }
    }
}

/// Others have a right to know that they read the words of an agent. So the person sees the mark in
/// the question too.
pub(super) fn sign(request: &mut Request) {
    let is_by_agent = is_by_agent(request);
    if let Command::Chat { action: ChatAction::Say { words, .. } } = &mut request.command
        && is_by_agent
        && !words.starts_with(AI_MARK)
    {
        words.insert_str(0, AI_MARK);
    }
}

fn is_by_agent(request: &Request) -> bool {
    let began = match (&request.actor, &request.step) {
        (Actor::System, Some(step)) => &step.actor,
        (actor, _) => actor,
    };
    request.code_was_patched || matches!(began, Actor::Agent(_))
}

/// One order of the protocol. A line break would begin another one.
fn order(line: &str) -> Result<IrcLine, OsError> {
    let read = IrcLine::parse(line).filter(|_| !line.contains(['\r', '\n', '\0']));
    read.ok_or_else(|| OsError::Invalid(tr("this is no command for a chat server").into()))
}

fn spoken_line(to: &str, words: &str, kind: SayKind) -> IrcLine {
    let (command, words) = match kind {
        SayKind::Message => ("PRIVMSG", words.to_string()),
        SayKind::Action => ("PRIVMSG", format!("\u{1}ACTION {words}\u{1}")),
        SayKind::Notice => ("NOTICE", words.to_string()),
    };
    IrcLine { command: command.into(), params: vec![to.into(), words], ..IrcLine::default() }
}

/// The words in lines that a server takes, broken between two words where that is possible.
fn pieces(to: &str, words: &str) -> Result<Vec<String>, OsError> {
    let is_wrong = |it: char| it.is_whitespace() || it.is_control() || it == ',';
    if to.is_empty() || to.starts_with(':') || to.contains(is_wrong) {
        let text = tr("a message goes to one channel or one person");
        return Err(OsError::Invalid(text.into()));
    }
    let room = WORDS_AND_TARGET.saturating_sub(to.len()).max(100);
    let mut pieces = Vec::new();
    for line in words.lines() {
        let line = without_controls(line);
        let mut rest = line.trim_end();
        while !rest.trim_start().is_empty() {
            let end = rest.floor_char_boundary(room);
            let is_last = end == rest.len();
            let space = rest[..end].rfind(' ').filter(|space| !is_last && *space > 0);
            let (piece, after) = rest.split_at(space.unwrap_or(end));
            pieces.push(piece.to_string());
            rest = after.trim_start();
        }
    }
    match pieces.len() {
        0 => Err(OsError::Invalid(tr("there is nothing to say").into())),
        count if count > MAX_LINES => {
            Err(OsError::Invalid(tr("this is too long for a chat. Send it in parts").into()))
        }
        _ => Ok(pieces),
    }
}

fn without_controls(words: &str) -> String {
    words
        .chars()
        .map(|it| if it == '\t' { ' ' } else { it })
        .filter(|it| !it.is_control())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_words_become_several_lines() {
        let words = "ñandú ".repeat(120);
        let lines = pieces("#salmos", &words).unwrap();
        assert_eq!((lines.len(), lines.join(" ")), (3, words.trim_end().to_string()));
        assert!(lines.iter().all(|line| line.len() <= WORDS_AND_TARGET - "#salmos".len()));
        let endless = pieces("#salmos", &"ñ".repeat(300)).unwrap();
        assert_eq!(endless.concat().chars().count(), 300);
        assert_eq!(pieces("ana", "one\r\n\ntwo\0\u{1}").unwrap(), ["one", "two"]);
        assert_eq!(pieces("ana", "  code").unwrap(), ["  code"]);
    }

    #[test]
    fn what_is_no_message_is_refused() {
        for (to, words) in
            [("", "a"), ("#a,#b", "a"), ("a b", "a"), ("a\r\nQUIT", "a"), ("ana", " \n ")]
        {
            assert!(pieces(to, words).is_err(), "{to:?} {words:?}");
        }
        assert!(pieces("ana", &"a\n".repeat(MAX_LINES + 1)).is_err());
        assert!(order("JOIN #a\r\nQUIT").is_err());
    }
}
