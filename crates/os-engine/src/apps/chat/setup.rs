//! The page where the person adds a network, or changes one.

use os_core::{
    ButtonKind, ChatSignIn, Command, Message, TextStyle, UiNode, to_translate, tr, tr_with,
};

use super::form::Form;
use super::model::{Model, Page, Place, Spot};
use super::nets::KNOWN;
use crate::apps::widgets::{
    button, checkbox, column, dim, forget_secret, input, row, scroll, section, spaced, text,
};

const SIGN_INS: [ChatSignIn; 5] = [
    ChatSignIn::None,
    ChatSignIn::Sasl,
    ChatSignIn::NickServ,
    ChatSignIn::WithNick,
    ChatSignIn::Server,
];

impl Model {
    pub fn view_setup(&self, form: &Form) -> UiNode {
        let network = &form.network;
        let title = match &form.old {
            Some(_) => tr_with("Settings of {network}", &[("network", &network.name)]),
            None => tr("Join a network").into(),
        };
        let mut parts = vec![text(title, TextStyle::Heading)];
        if form.old.is_none() {
            parts.push(dim(tr(
                "IRC is a chat that belongs to nobody. Pick a network and a nick, and talk to the people there.",
            )));
            let own = (tr("Another server").to_string(), tr("You know its address").to_string());
            let known = KNOWN.iter().map(|it| (it.name.to_string(), tr(it.about).to_string()));
            let (items, notes) = known.chain([own]).unzip();
            parts.push(UiNode::List {
                depths: Vec::new(),
                selected: None,
                drops: Vec::new(),
                gives: Vec::new(),
                id: "network".into(),
                items,
                notes,
                icons: Vec::new(),
                selected_index: Some(form.choice),
                tones: Vec::new(),
            });
        }
        if form.is_own() {
            parts.push(section(
                tr("Server"),
                vec![
                    row(vec![
                        input("host", &network.host, "irc.example.org"),
                        input("port", &form.port, tr("Port")),
                    ]),
                    checkbox("tls", tr("Encrypted"), network.tls),
                ],
            ));
            if !network.tls {
                parts.push(dim(tr(
                    "Everybody on the way can read what you write, and your password too.",
                )));
            }
        }
        parts.push(section(
            tr("Your nick"),
            vec![input("nick", &network.nick, tr("How others see you"))],
        ));
        parts.push(self.view_account(form));
        if form.shows_all {
            parts.push(section(
                tr("More"),
                vec![
                    input("name", &network.name, tr("The name of the network in the list")),
                    input(
                        "channels",
                        &form.channels,
                        tr("Channels to go to, such as #linux, #rust"),
                    ),
                    checkbox("starts", tr("Connect when SalmIRC opens"), form.starts),
                ],
            ));
        }
        let mut buttons = vec![UiNode::button("save", tr("Connect"), ButtonKind::Primary)];
        if !self.places.is_empty() {
            buttons.push(button("cancel", tr("Cancel"), true));
        }
        if !form.shows_all {
            buttons.push(UiNode::button("more", tr("More options"), ButtonKind::Plain));
        }
        if form.old.is_some() {
            buttons.push(UiNode::button("remove", tr("Remove this network"), ButtonKind::Plain));
        }
        // These stay on the screen while the rest scrolls.
        let problem = form.problem.clone().map(|problem| text(problem, TextStyle::Error));
        let below = problem.into_iter().chain([row(buttons)]).collect();
        spaced(8, vec![scroll("setup", vec![spaced(16, parts)]), column(below)])
    }

    /// Who the person is there. The password goes from the field to the keyring, and no app sees it.
    fn view_account(&self, form: &Form) -> UiNode {
        let network = &form.network;
        let known = KNOWN.get(form.choice);
        let mut parts = vec![match known {
            Some(_) => checkbox(
                "account_here",
                tr("I have an account here"),
                network.sign_in != ChatSignIn::None,
            ),
            None => UiNode::Select {
                id: "sign_in".into(),
                options: SIGN_INS.map(|it| tr(sign_in_in_words(it)).to_string()).to_vec(),
                selected_index: SIGN_INS.iter().position(|it| *it == network.sign_in).unwrap_or(0),
            },
        }];
        if network.sign_in == ChatSignIn::None {
            if let Some(known) = known {
                parts.push(dim(tr_with(
                    "You don't need one to talk. You get one at {page}.",
                    &[("page", &known.page)],
                )));
            }
            return section(tr("Account"), parts);
        }
        if network.sign_in == ChatSignIn::Sasl {
            parts.push(input(
                "account",
                &network.account,
                tr("Name of the account, if it is not your nick"),
            ));
        }
        let mut wanted = network.clone();
        if let Ok(finished) = form.finished(&self.places) {
            wanted = finished;
        } else if form.old.is_none() {
            wanted.id = form.new_id(network, &self.places);
        }
        let is_kept = self.has_key(&wanted);
        let example = if is_kept {
            tr("Type another password to replace it, and press Enter")
        } else {
            tr("Type your password and press Enter")
        };
        let mut field = input(&format!("os.secret:{}", wanted.key_name()), "", example);
        if let UiNode::Input { secret, .. } = &mut field {
            *secret = true;
        }
        parts.push(field);
        let place = match self.from_os.keys_go_to.as_str() {
            "" => tr("a safe place"),
            place => place,
        };
        parts.push(dim(if is_kept {
            tr_with("Your password is saved in {place}", &[("place", &place)])
        } else {
            tr_with("It is kept in {place}. No app and no agent can read it.", &[("place", &place)])
        }));
        section(tr("Account"), parts)
    }

    pub fn use_setup(&mut self, msg: &Message) -> Vec<Command> {
        let Page::Setup(form) = &mut self.page else { return Vec::new() };
        let value = || msg.text("value").unwrap_or_default().to_string();
        let is_checked = msg.payload["checked"] == true;
        match msg.msg_type.as_str() {
            "network" => form.choose(msg.index("index").unwrap_or_default().min(KNOWN.len())),
            "host" => form.network.host = value(),
            "port" => form.port = value(),
            "tls" => form.network.tls = is_checked,
            "nick" => form.network.nick = value(),
            "account" => form.network.account = value(),
            "name" => form.network.name = value(),
            "channels" => form.channels = value(),
            "starts" => form.starts = is_checked,
            "more" => form.shows_all = true,
            "sign_in" => {
                let index = msg.index("index").unwrap_or_default();
                form.network.sign_in = SIGN_INS.get(index).copied().unwrap_or_default();
            }
            "account_here" => {
                let known = KNOWN.get(form.choice).filter(|_| is_checked);
                form.network.sign_in = known.map_or(ChatSignIn::None, |known| known.sign_in);
            }
            "cancel" => self.page = Page::Talk,
            "remove" => return self.remove_network(),
            "save" => return self.save_network(),
            _ => {}
        }
        // Enter in one of the lines is the same as the button.
        if msg.payload["submit"] == true { self.save_network() } else { Vec::new() }
    }

    /// A password is in its safe place now. Whoever clicked on the button before that is done.
    pub fn take_password(&mut self) -> Vec<Command> {
        match &self.page {
            Page::Setup(form) if form.waits_for_password => self.save_network(),
            _ => Vec::new(),
        }
    }

    fn save_network(&mut self) -> Vec<Command> {
        let Page::Setup(form) = &mut self.page else { return Vec::new() };
        form.waits_for_password = false;
        let network = match form.finished(&self.places) {
            Ok(network) => network,
            Err(problem) => {
                form.problem = Some(problem.into());
                return Vec::new();
            }
        };
        if network.sign_in != ChatSignIn::None
            && !self.from_os.secrets.contains(&network.key_name())
        {
            form.waits_for_password = true;
            form.problem = Some(tr("Type your password in its field and press Enter first").into());
            return Vec::new();
        }
        let (starts, channels) = (form.starts, std::mem::take(&mut form.channels));
        let old = form.old.take();
        let at = match old.and_then(|old| self.place_of(&old)) {
            Some(at) => {
                self.go_out(at);
                let place = &mut self.places[at];
                (place.starts, place.rooms[0].name) = (starts, network.name.clone());
                place.network = network;
                at
            }
            None => {
                self.places.push(Place::new(network, starts));
                self.places.len() - 1
            }
        };
        let place = &mut self.places[at];
        for name in channels.split([',', ' ']).filter(|name| !name.is_empty()) {
            let name = if place.traits.is_channel(name) { name.into() } else { format!("#{name}") };
            let room = place.open(&name);
            place.rooms[room].is_wanted = true;
        }
        let room = usize::from(place.rooms.len() > 1);
        self.go(Spot { place: at, room });
        self.connect(at)
    }

    /// Its password goes too.
    fn remove_network(&mut self) -> Vec<Command> {
        let Page::Setup(form) = &self.page else { return Vec::new() };
        let Some(at) = form.old.as_deref().and_then(|old| self.place_of(old)) else {
            return Vec::new();
        };
        let mut commands = self.disconnect(at, "");
        let key = self.places[at].network.key_name();
        if self.from_os.secrets.contains(&key) {
            commands.push(forget_secret(&key));
        }
        self.places.remove(at);
        (self.at, self.page) = (Spot::default(), Page::Talk);
        if self.places.is_empty() {
            self.page = first_page();
        }
        commands
    }
}

fn sign_in_in_words(sign_in: ChatSignIn) -> &'static str {
    match sign_in {
        ChatSignIn::None => to_translate("Without an account"),
        ChatSignIn::Sasl => to_translate("With an account, while connecting (SASL)"),
        ChatSignIn::NickServ => to_translate("With an account, at NickServ"),
        ChatSignIn::WithNick => to_translate("With the password of the nick, as on Chat Hispano"),
        ChatSignIn::Server => to_translate("With a password for the server"),
    }
}

/// Without a network there is nothing else to show.
pub fn first_page() -> Page {
    Page::Setup(Box::new(Form::new("")))
}
