//! Networks that people know, ready to pick. Their names and addresses are facts, and none of them has
//! anything to do with SalmOS.

use os_core::{ChatSignIn, Network, to_translate};

pub struct Known {
    pub id: &'static str,
    pub name: &'static str,
    host: &'static str,
    /// Who talks there.
    pub about: &'static str,
    /// How it wants to hear the password of an account.
    pub sign_in: ChatSignIn,
    /// Where a person gets an account.
    pub page: &'static str,
    /// What its rules say about agents, when they say something.
    pub rule: Option<&'static str>,
}

/// All of them are encrypted, on the usual port for that.
pub const KNOWN: [Known; 5] = [
    Known {
        id: "chathispano",
        name: "Chat Hispano",
        host: "ssl.chathispano.com",
        about: to_translate("In Spanish, about everything"),
        sign_in: ChatSignIn::WithNick,
        page: "chathispano.com/regnick",
        rule: None,
    },
    Known {
        id: "libera",
        name: "Libera.Chat",
        host: "irc.libera.chat",
        about: to_translate("Free software and open projects"),
        sign_in: ChatSignIn::Sasl,
        page: "libera.chat/guides/registration",
        rule: Some(to_translate(
            "Libera.Chat allows this only where the operators of the channel have agreed, and they \
             must have told everybody there. Ask them first.",
        )),
    },
    Known {
        id: "oftc",
        name: "OFTC",
        host: "irc.oftc.net",
        about: to_translate("Debian and other free software"),
        sign_in: ChatSignIn::NickServ,
        page: "oftc.net/Services",
        rule: None,
    },
    Known {
        id: "rizon",
        name: "Rizon",
        host: "irc.rizon.net",
        about: to_translate("Anime, games and more"),
        sign_in: ChatSignIn::Sasl,
        page: "wiki.rizon.net",
        rule: None,
    },
    Known {
        id: "hackint",
        name: "hackint",
        host: "irc.hackint.org",
        about: to_translate("Hackers and their clubs"),
        sign_in: ChatSignIn::Sasl,
        page: "hackint.org",
        rule: None,
    },
];

/// The usual port for encrypted connections.
pub const PORT: u16 = 6697;

impl Known {
    pub fn network(&self) -> Network {
        Network {
            id: self.id.into(),
            name: self.name.into(),
            host: self.host.into(),
            port: PORT,
            tls: true,
            ..Network::default()
        }
    }
}

/// What the rules of a network say about agents. A network that the person wrote themselves counts
/// too, when its address is there.
pub fn rule_of(network: &Network) -> Option<&'static str> {
    let home = |host: &str| host.split_once('.').map(|(_, home)| home.to_lowercase());
    KNOWN.iter().find(|known| home(known.host) == home(&network.host))?.rule
}
