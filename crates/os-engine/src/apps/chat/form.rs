//! What the person fills in about a network, before it is kept.

use os_core::{Network, tr};

use super::model::Place;
use super::nets::{KNOWN, PORT};

/// What the person has chosen so far.
pub struct Form {
    /// The id of the network that they change. `None` for a new one.
    pub old: Option<String>,
    /// One of [`KNOWN`], or a server of their own after the last one.
    pub choice: usize,
    pub network: Network,
    pub port: String,
    /// With commas between them.
    pub channels: String,
    pub starts: bool,
    pub shows_all: bool,
    pub problem: Option<String>,
    /// The person wanted to connect before the password was there.
    pub waits_for_password: bool,
}

impl Form {
    pub fn new(nick: &str) -> Form {
        let network = Network { nick: nick.into(), ..KNOWN[0].network() };
        Form {
            old: None,
            choice: 0,
            port: network.port.to_string(),
            network,
            channels: String::new(),
            starts: true,
            shows_all: false,
            problem: None,
            waits_for_password: false,
        }
    }

    pub fn of(place: &Place) -> Form {
        let network = place.network.clone();
        Form {
            old: Some(network.id.clone()),
            choice: KNOWN.len(),
            port: network.port.to_string(),
            network,
            starts: place.starts,
            shows_all: true,
            ..Form::new("")
        }
    }

    pub fn is_own(&self) -> bool {
        self.choice >= KNOWN.len()
    }

    pub fn choose(&mut self, choice: usize) {
        let nick = std::mem::take(&mut self.network.nick);
        self.choice = choice;
        let known = KNOWN.get(choice).map(|known| known.network());
        let own = || Network { port: PORT, tls: true, ..Network::default() };
        self.network = Network { nick, ..known.unwrap_or_else(own) };
        (self.port, self.problem) = (self.network.port.to_string(), None);
    }

    /// The network as it would be kept.
    pub fn finished(&self, places: &[Place]) -> Result<Network, &'static str> {
        let mut network = self.network.clone();
        for text in [&mut network.host, &mut network.nick, &mut network.account, &mut network.name]
        {
            *text = text.trim().into();
        }
        let is_wrong = |text: &str| text.contains(|it: char| it.is_whitespace() || it.is_control());
        if network.host.is_empty() || is_wrong(&network.host) {
            return Err(tr("Write the address of a server, such as irc.example.org"));
        }
        let begins_wrong = |it: char| it.is_ascii_digit() || "-#&:@+~%".contains(it);
        if network.nick.is_empty()
            || is_wrong(&network.nick)
            || network.nick.starts_with(begins_wrong)
        {
            return Err(tr("Write a nick without spaces that begins with a letter"));
        }
        network.port =
            self.port.trim().parse().map_err(|_| tr("The port is a number, usually 6697"))?;
        if network.name.is_empty() {
            network.name = network.host.clone();
        }
        if self.old.is_none() {
            network.id = self.new_id(&network, places);
        }
        Ok(network)
    }

    /// The password is kept under this name, so it has to be there before the network is.
    pub fn new_id(&self, network: &Network, places: &[Place]) -> String {
        let host = network.host.to_lowercase();
        let plain = |it: char| if it.is_ascii_alphanumeric() { it } else { '-' };
        let id: String =
            if self.is_own() { host.chars().map(plain).collect() } else { network.id.clone() };
        let id = if id.is_empty() { "own".into() } else { id };
        let is_taken = |id: &String| places.iter().any(|place| place.network.id == *id);
        let others = (2..).map(|number| format!("{id}-{number}"));
        [id.clone()].into_iter().chain(others).find(|id| !is_taken(id)).unwrap_or(id)
    }
}
