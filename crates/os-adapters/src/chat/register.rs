//! What is said between a new connection and the moment when the server lets somebody in: which
//! abilities both have, the nick, and the password in the way that the network wants it.

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use os_core::{ChatSignIn, IrcLine, Network, tr, tr_with};

/// The abilities that the Chat app can use, by their IRCv3 names.
const WANTED: [&str; 14] = [
    "message-tags",
    "server-time",
    "batch",
    "multi-prefix",
    "userhost-in-names",
    "away-notify",
    "account-notify",
    "extended-join",
    "chghost",
    "setname",
    "invite-notify",
    "cap-notify",
    "draft/chathistory",
    "chathistory",
];
const SASL: &str = "sasl";
/// The longest piece of an answer in `AUTHENTICATE`.
const PIECE: usize = 400;
/// How many other nicks to try when the wanted one is in use.
const MAX_TRIES: usize = 5;

pub struct Registration<'a> {
    network: &'a Network,
    password: Option<&'a str>,
    pub nick: String,
    tries: usize,
    offered: Vec<String>,
    pub abilities: Vec<String>,
    /// The server has said welcome, but the network has not yet confirmed who this is.
    pub is_welcome: bool,
}

#[derive(Debug, PartialEq)]
pub enum Step {
    Send(Vec<String>),
    /// The person is in.
    Done,
    /// It makes no sense to try again.
    Refused(String),
    Wait,
}

impl<'a> Registration<'a> {
    pub fn new(network: &'a Network, password: Option<&'a str>) -> Self {
        Registration {
            network,
            password,
            nick: network.nick.clone(),
            tries: 0,
            offered: Vec::new(),
            abilities: Vec::new(),
            is_welcome: false,
        }
    }

    /// The first lines.
    pub fn begin(&self) -> Vec<String> {
        let password = self.password.filter(|_| self.network.sign_in == ChatSignIn::Server);
        let mut lines: Vec<String> = password.map(|it| format!("PASS :{it}")).into_iter().collect();
        lines.push("CAP LS 302".into());
        lines.push(format!("NICK {}", self.nick));
        // The second one is the real name. Many people see it, so it tells nothing.
        lines.push(format!("USER {} 0 * :{}", user_name(&self.network.nick), self.network.nick));
        lines
    }

    pub fn hear(&mut self, line: &IrcLine) -> Step {
        match line.command.as_str() {
            "CAP" => self.hear_abilities(line),
            "AUTHENTICATE" if line.param(0) == "+" => {
                let account = self.network.account();
                let words = format!("\0{account}\0{}", self.password.unwrap_or_default());
                Step::Send(in_pieces(&STANDARD.encode(words)))
            }
            "903" | "907" => Step::Send(vec!["CAP END".into()]),
            "902" | "904" | "905" | "906" | "908" => Step::Refused(tr_with(
                "{network} did not accept the account or its password",
                &[("network", &self.network.name)],
            )),
            "464" if !self.is_welcome => Step::Refused(tr_with(
                "{network} did not accept the password",
                &[("network", &self.network.name)],
            )),
            "432" if !self.is_welcome => Step::Refused(tr_with(
                "{network} does not allow the nick {nick}",
                &[("network", &self.network.name), ("nick", &self.nick)],
            )),
            "433" | "436" | "437" if !self.is_welcome => self.try_other_nick(),
            "001" => {
                self.is_welcome = true;
                self.nick = line.param(0).into();
                self.say_who()
            }
            "900" if self.is_welcome => Step::Done,
            "NICK" if self.is_welcome && line.nick() == self.nick => {
                self.nick = line.last().into();
                Step::Done
            }
            // The service answers in words. Whether they are good or bad, there is no more to wait for.
            "NOTICE" if self.is_welcome && line.nick().eq_ignore_ascii_case(self.service()) => {
                Step::Done
            }
            "433" | "464" | "432" if self.is_welcome => Step::Done,
            _ => Step::Wait,
        }
    }

    fn hear_abilities(&mut self, line: &IrcLine) -> Step {
        let names = line.last().split_whitespace().map(|it| it.split('=').next().unwrap_or(it));
        let wants_sasl = self.network.sign_in == ChatSignIn::Sasl;
        match line.param(1) {
            "LS" => {
                self.offered.extend(names.map(String::from));
                if line.param(2) == "*" && line.params.len() > 3 {
                    return Step::Wait;
                }
                let has = |name: &str| self.offered.iter().any(|offered| offered == name);
                if wants_sasl && !has(SASL) {
                    return Step::Refused(tr_with(
                        "{network} can't check a password while connecting. Choose another way to sign in",
                        &[("network", &self.network.name)],
                    ));
                }
                let mut wanted: Vec<&str> = WANTED.into_iter().filter(|name| has(name)).collect();
                wanted.extend(wants_sasl.then_some(SASL));
                if wanted.is_empty() {
                    Step::Send(vec!["CAP END".into()])
                } else {
                    Step::Send(vec![format!("CAP REQ :{}", wanted.join(" "))])
                }
            }
            "ACK" => {
                self.abilities.extend(names.map(String::from));
                if wants_sasl {
                    Step::Send(vec!["AUTHENTICATE PLAIN".into()])
                } else {
                    Step::Send(vec!["CAP END".into()])
                }
            }
            "NAK" if wants_sasl => {
                Step::Refused(tr("the server did not let anybody sign in").into())
            }
            "NAK" => Step::Send(vec!["CAP END".into()]),
            _ => Step::Wait,
        }
    }

    fn try_other_nick(&mut self) -> Step {
        self.tries += 1;
        if self.tries > MAX_TRIES {
            return Step::Refused(tr("this nick and similar ones are in use").into());
        }
        self.nick.push('_');
        Step::Send(vec![format!("NICK {}", self.nick)])
    }

    /// After the welcome: the ways to sign in that come only now.
    fn say_who(&self) -> Step {
        let Some(password) = self.password else { return Step::Done };
        let Network { nick, sign_in, .. } = self.network;
        match sign_in {
            ChatSignIn::NickServ => {
                let account = self.network.account();
                Step::Send(vec![format!("PRIVMSG NickServ :IDENTIFY {account} {password}")])
            }
            // With `!` it also throws out the connection that still has the nick, such as one's own
            // after a break.
            ChatSignIn::WithNick => {
                let sign = if self.nick.eq_ignore_ascii_case(nick) { ':' } else { '!' };
                Step::Send(vec![format!("NICK {nick}{sign}{password}")])
            }
            ChatSignIn::None | ChatSignIn::Sasl | ChatSignIn::Server => Step::Done,
        }
    }

    /// Who answers about the sign-in. Chat Hispano, the network that signs in with the nick, writes the name of
    /// its service `NiCK`.
    fn service(&self) -> &str {
        if self.network.sign_in == ChatSignIn::WithNick { "NiCK" } else { "NickServ" }
    }
}

/// Servers accept only simple letters here, and at most ten.
fn user_name(nick: &str) -> String {
    let name: String = nick.chars().filter(char::is_ascii_alphanumeric).take(10).collect();
    if name.is_empty() { "salmos".into() } else { name.to_lowercase() }
}

/// An answer that fills its last piece needs an empty one after it.
fn in_pieces(answer: &str) -> Vec<String> {
    let pieces = answer.as_bytes().chunks(PIECE).map(|it| String::from_utf8_lossy(it).into_owned());
    let end = answer.len().is_multiple_of(PIECE).then(|| "+".to_string());
    pieces.chain(end).map(|piece| format!("AUTHENTICATE {piece}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn network(sign_in: ChatSignIn) -> Network {
        let (id, name, nick) = ("test".into(), "Test".into(), "Dani".into());
        Network { id, name, nick, sign_in, ..Network::default() }
    }

    fn hear(registration: &mut Registration, line: &str) -> Step {
        registration.hear(&IrcLine::parse(line).unwrap())
    }

    fn sends(lines: &[&str]) -> Step {
        Step::Send(lines.iter().map(|line| line.to_string()).collect())
    }

    #[test]
    fn it_signs_in_with_sasl_before_the_welcome() {
        let network = network(ChatSignIn::Sasl);
        let mut it = Registration::new(&network, Some("pass word"));
        assert_eq!(it.begin(), ["CAP LS 302", "NICK Dani", "USER dani 0 * :Dani"]);
        assert_eq!(hear(&mut it, ":s CAP * LS * :batch multi-prefix"), Step::Wait);
        let step = hear(&mut it, ":s CAP * LS :sasl=PLAIN,EXTERNAL server-time other");
        assert_eq!(step, sends(&["CAP REQ :server-time batch multi-prefix sasl"]));
        let step = hear(&mut it, ":s CAP * ACK :server-time batch multi-prefix sasl");
        assert_eq!(step, sends(&["AUTHENTICATE PLAIN"]));
        let step = hear(&mut it, "AUTHENTICATE +");
        assert_eq!(step, sends(&["AUTHENTICATE AERhbmkAcGFzcyB3b3Jk"]));
        assert_eq!(hear(&mut it, ":s 903 Dani :ok"), sends(&["CAP END"]));
        assert_eq!(hear(&mut it, ":s 001 Dani :Welcome"), Step::Done);
        assert!(it.abilities.contains(&"server-time".into()));
    }

    #[test]
    fn a_wrong_password_ends_it() {
        let network = network(ChatSignIn::Sasl);
        let mut it = Registration::new(&network, Some("wrong"));
        assert!(matches!(hear(&mut it, ":s 904 * :failed"), Step::Refused(_)));
        assert!(matches!(hear(&mut it, ":s CAP * LS :batch"), Step::Refused(_)), "never without");
    }

    #[test]
    fn an_old_server_without_abilities_works_too() {
        let network = network(ChatSignIn::None);
        let mut it = Registration::new(&network, None);
        assert_eq!(hear(&mut it, ":s 421 * CAP :Unknown command"), Step::Wait);
        assert_eq!(hear(&mut it, ":s 433 * Dani :in use"), sends(&["NICK Dani_"]));
        assert_eq!(hear(&mut it, ":s 001 Dani_ :Welcome"), Step::Done);
        assert_eq!(it.nick, "Dani_");
    }

    #[test]
    fn services_hear_the_password_after_the_welcome() {
        let nickserv = network(ChatSignIn::NickServ);
        let mut it = Registration::new(&nickserv, Some("secret"));
        let step = hear(&mut it, ":s 001 Dani :Welcome");
        assert_eq!(step, sends(&["PRIVMSG NickServ :IDENTIFY Dani secret"]));
        assert_eq!(hear(&mut it, ":s NOTICE Dani :hello"), Step::Wait);
        assert_eq!(hear(&mut it, ":NickServ!n@s NOTICE Dani :You are in"), Step::Done);

        let with_nick = network(ChatSignIn::WithNick);
        let mut it = Registration::new(&with_nick, Some("secret"));
        assert_eq!(hear(&mut it, ":s 001 Dani :Welcome"), sends(&["NICK Dani:secret"]));
        let mut it = Registration::new(&with_nick, Some("secret"));
        hear(&mut it, ":s 433 * Dani :in use");
        assert_eq!(hear(&mut it, ":s 001 Dani_ :Welcome"), sends(&["NICK Dani!secret"]));
        assert_eq!(hear(&mut it, ":Dani_!d@h NICK :Dani"), Step::Done);
        assert_eq!(it.nick, "Dani");
    }

    #[test]
    fn long_answers_go_in_pieces() {
        assert_eq!(in_pieces(&"a".repeat(401)).len(), 2);
        assert_eq!(in_pieces(&"a".repeat(400))[1], "AUTHENTICATE +");
    }
}
