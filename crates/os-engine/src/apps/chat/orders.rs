//! What the person writes: words for others, or an order such as `/join #salmos`.

use os_core::ui::ChatKind;
use os_core::{ChatAction, Command, IrcLine, SayKind, to_translate, tr, tr_with};

use super::model::{Model, Page, Spot};
use super::people::is_service;
use super::room::RoomKind;

/// What the person says when they leave a network.
const GOODBYE: &str = "SalmIRC";

/// The large networks have thousands of channels with nobody but their owner.
const MANY_CHANNELS: usize = 1000;

pub struct Order {
    pub name: &'static str,
    values: &'static str,
    about: &'static str,
}

const fn order(name: &'static str, values: &'static str, about: &'static str) -> Order {
    Order { name, values, about }
}

/// All orders, the most useful first. The values are as people know them from other programs.
pub const ORDERS: [Order; 33] = [
    order("join", "#channel [password]", to_translate("Go to a channel")),
    order("part", "[#channel]", to_translate("Leave a channel")),
    order("msg", "nick words", to_translate("Write to one person")),
    order("query", "nick [words]", to_translate("Open a private chat")),
    order("me", "words", to_translate("Say what you are doing")),
    order("nick", "nick", to_translate("Change your nick")),
    order("away", "[reason]", to_translate("Say that you are away")),
    order("back", "", to_translate("Say that you are back")),
    order("whois", "nick", to_translate("Ask who somebody is")),
    order("list", "", to_translate("See all channels")),
    order("topic", "[words]", to_translate("Set the topic of the channel")),
    order("invite", "nick", to_translate("Invite somebody to this channel")),
    order("ignore", "nick", to_translate("Don't hear somebody any more")),
    order("unignore", "nick", to_translate("Hear them again")),
    order("notice", "nick words", to_translate("Send words that no program answers")),
    order("names", "", to_translate("Ask again who is in the channel")),
    order("clear", "", to_translate("Clear this conversation")),
    order("ns", "words", to_translate("Write to NickServ, which looks after nicks")),
    order("cs", "words", to_translate("Write to ChanServ, which looks after channels")),
    order("op", "nick", to_translate("Make somebody an operator")),
    order("deop", "nick", to_translate("Take that right away")),
    order("voice", "nick", to_translate("Give somebody a voice")),
    order("devoice", "nick", to_translate("Take that right away")),
    order("kick", "nick [reason]", to_translate("Throw somebody out")),
    order("ban", "nick", to_translate("Don't let somebody in any more")),
    order("unban", "nick", to_translate("Let them in again")),
    order("mode", "[modes]", to_translate("Change how the channel works")),
    order("connect", "", to_translate("Connect to this network")),
    order("disconnect", "[words]", to_translate("Leave this network")),
    order("quit", "[words]", to_translate("Leave this network")),
    order("raw", "line", to_translate("Send a line as it is")),
    order("quote", "line", to_translate("Send a line as it is")),
    order("help", "", to_translate("Show all orders")),
];

/// One line of the protocol. The last value can have spaces.
pub fn send_line(network: &str, command: &str, params: &[&str]) -> Command {
    let params = params.iter().map(ToString::to_string).collect();
    let line = IrcLine { command: command.into(), params, ..IrcLine::default() }.to_string();
    Command::Chat { action: ChatAction::Do { network: network.into(), line } }
}

pub fn say_to(network: &str, to: &str, words: &str, kind: SayKind) -> Command {
    let (network, to, words) = (network.into(), to.into(), words.into());
    Command::Chat { action: ChatAction::Say { network, to, words, kind } }
}

impl Model {
    /// Enter was pressed. What did not work stays in the line, and the conversation says why.
    pub fn submit(&mut self, text: &str) -> Vec<Command> {
        let text = text.trim_end();
        if text.is_empty() {
            return Vec::new();
        }
        let result = match text.strip_prefix('/') {
            // `//` is for words that begin with one.
            Some(rest) if rest.starts_with('/') => self.speak(rest, SayKind::Message),
            Some(order) => self.obey(order),
            None => self.speak(text, SayKind::Message),
        };
        let is_fine = result.is_ok();
        if is_fine && !can_have_password(text) {
            self.typing.keep(text);
        }
        self.typing.forget();
        let commands = result.unwrap_or_else(|problem| {
            self.answer(ChatKind::Problem, problem);
            Vec::new()
        });
        if let Some(room) = self.room_mut() {
            room.draft = if is_fine { String::new() } else { text.into() };
        }
        commands
    }

    /// Words for the conversation that the person sees.
    fn speak(&mut self, words: &str, kind: SayKind) -> Result<Vec<Command>, String> {
        let network = self.network_on()?;
        let Some(room) = self.room() else { return Ok(Vec::new()) };
        match room.kind {
            RoomKind::Server => Err(tr("Only the server is here. Go to a channel with /join, or write to somebody with /msg").into()),
            RoomKind::Channel if !room.is_in => {
                Err(tr_with("You are not in {name}", &[("name", &room.name)]))
            }
            _ => Ok(vec![say_to(&network, &room.name, words, kind)]),
        }
    }

    fn network_on(&self) -> Result<String, String> {
        let place = self.place().filter(|place| place.is_on());
        let place = place.ok_or_else(|| tr("You are not connected to this network").to_string())?;
        Ok(place.network.id.clone())
    }

    fn obey(&mut self, order: &str) -> Result<Vec<Command>, String> {
        let (name, rest) = order.split_once(' ').unwrap_or((order, ""));
        let (name, rest) = (name.to_lowercase(), rest.trim());
        // These need no connection.
        match name.as_str() {
            "help" => return Ok(self.show_help()),
            "clear" => {
                if let Some(room) = self.room_mut() {
                    room.clear();
                }
                return Ok(Vec::new());
            }
            "ignore" | "unignore" if !rest.is_empty() => {
                return Ok(self.ignore(rest, name == "ignore"));
            }
            "connect" | "server" => return Ok(self.connect(self.at.place)),
            "disconnect" | "quit" => return Ok(self.disconnect(self.at.place, rest)),
            _ => {}
        }
        let network = self.network_on()?;
        let line = |command: &str, params: &[&str]| Ok(vec![send_line(&network, command, params)]);
        let (first, after) = rest.split_once(' ').unwrap_or((rest, ""));
        let after = after.trim();
        let channel = self.room().filter(|room| room.kind == RoomKind::Channel);
        let channel = channel.map(|room| room.name.clone());
        let needs_channel = || tr("This works only in a channel").to_string();
        match (name.as_str(), first) {
            ("list", _) => Ok(self.list_channels()),
            ("back", _) => line("AWAY", &[]),
            ("away", "") => line("AWAY", &[tr("Away")]),
            ("away", _) => line("AWAY", &[rest]),
            ("part" | "leave" | "close", _) => self.leave_named(first),
            ("names", _) => line("NAMES", &[&channel.ok_or_else(needs_channel)?]),
            ("topic", _) => {
                let channel = channel.ok_or_else(needs_channel)?;
                if rest.is_empty() {
                    line("TOPIC", &[&channel])
                } else {
                    line("TOPIC", &[&channel, rest])
                }
            }
            ("mode", _) => {
                let channel = channel.ok_or_else(needs_channel)?;
                let values: Vec<&str> =
                    [channel.as_str()].into_iter().chain(rest.split_whitespace()).collect();
                line("MODE", &values)
            }
            // The others need a value.
            (_, "") => Err(self.what_is_missing(&name)),
            ("join" | "j", _) => Ok(self.join(self.at.place, first, after)),
            ("me", _) => self.speak(rest, SayKind::Action),
            ("nick", _) => line("NICK", &[first]),
            ("whois" | "w", _) => line("WHOIS", &[first]),
            ("raw" | "quote", _) => {
                Ok(vec![Command::Chat { action: ChatAction::Do { network, line: rest.into() } }])
            }
            ("ns", _) => Ok(vec![say_to(&network, "NickServ", rest, SayKind::Message)]),
            ("cs", _) => Ok(vec![say_to(&network, "ChanServ", rest, SayKind::Message)]),
            ("query" | "q", _) => {
                let spot = self.open(self.at.place, first);
                self.go(spot);
                let words =
                    (!after.is_empty()).then(|| say_to(&network, first, after, SayKind::Message));
                Ok(words.into_iter().collect())
            }
            ("msg" | "m" | "notice", _) if after.is_empty() => Err(self.what_is_missing(&name)),
            ("msg" | "m", _) => Ok(vec![say_to(&network, first, after, SayKind::Message)]),
            ("notice", _) => Ok(vec![say_to(&network, first, after, SayKind::Notice)]),
            ("invite", _) => line("INVITE", &[first, &channel.ok_or_else(needs_channel)?]),
            ("kick", _) => line("KICK", &[&channel.ok_or_else(needs_channel)?, first, after]),
            ("op" | "deop" | "voice" | "devoice" | "ban" | "unban", _) => {
                let change = match name.as_str() {
                    "op" => "+o",
                    "deop" => "-o",
                    "voice" => "+v",
                    "devoice" => "-v",
                    "ban" => "+b",
                    _ => "-b",
                };
                let is_mask = first.contains(['!', '@', '*']) || !change.ends_with('b');
                let whom = if is_mask { first.to_string() } else { format!("{first}!*@*") };
                line("MODE", &[&channel.ok_or_else(needs_channel)?, change, &whom])
            }
            _ => Err(self.what_is_missing(&name)),
        }
    }

    /// How an order is written, or that there is none.
    fn what_is_missing(&self, name: &str) -> String {
        match ORDERS.iter().find(|order| order.name == name) {
            Some(Order { values, .. }) => {
                tr_with("Write it like this: {order}", &[("order", &format!("/{name} {values}"))])
            }
            None => {
                tr_with("There is no order /{name}. /help shows all of them", &[("name", &name)])
            }
        }
    }

    fn show_help(&mut self) -> Vec<Command> {
        for Order { name, values, about } in &ORDERS {
            let order = format!("/{name} {values}");
            self.answer(ChatKind::News, format!("{}  ·  {}", order.trim_end(), tr(about)));
        }
        Vec::new()
    }

    pub fn ignore(&mut self, nick: &str, is_ignored: bool) -> Vec<Command> {
        let Some(place) = self.place() else { return Vec::new() };
        let folded = place.traits.fold(nick);
        self.ignored.retain(|known| *known != folded);
        let text = if is_ignored {
            self.ignored.push(folded);
            tr_with("You don't hear {nick} any more", &[("nick", &nick)])
        } else {
            tr_with("You hear {nick} again", &[("nick", &nick)])
        };
        self.answer(ChatKind::News, text);
        Vec::new()
    }

    /// Goes to a channel. It comes to the front when the server lets the person in.
    pub fn join(&mut self, at: usize, names: &str, password: &str) -> Vec<Command> {
        let Some(place) = self.places.get_mut(at) else { return Vec::new() };
        let names: Vec<String> = names
            .split(',')
            .filter(|name| !name.is_empty())
            .map(
                |name| {
                    if place.traits.is_channel(name) { name.into() } else { format!("#{name}") }
                },
            )
            .collect();
        let network = place.network.id.clone();
        if let [name] = &names[..]
            && let Some(room) = place.find(name).filter(|room| place.rooms[*room].is_in)
        {
            self.go(Spot { place: at, room });
            return Vec::new();
        }
        for name in &names {
            let folded = place.traits.fold(name);
            if !password.is_empty() {
                place.keys.insert(folded.clone(), password.into());
            }
            place.asked.insert(folded);
        }
        let names = names.join(",");
        let params =
            if password.is_empty() { vec![names.as_str()] } else { vec![&names, password] };
        vec![send_line(&network, "JOIN", &params)]
    }

    fn leave_named(&mut self, name: &str) -> Result<Vec<Command>, String> {
        let spot = match name {
            "" => Some(self.at),
            name => {
                self.place().and_then(|place| place.find(name)).map(|room| Spot { room, ..self.at })
            }
        };
        let spot = spot.filter(|spot| spot.room > 0);
        let spot = spot.ok_or_else(|| tr("This works only in a channel").to_string())?;
        Ok(self.leave(spot))
    }

    /// Closes a conversation, and leaves the channel.
    pub fn leave(&mut self, spot: Spot) -> Vec<Command> {
        let Some(room) = self.places.get(spot.place).and_then(|place| place.rooms.get(spot.room))
        else {
            return Vec::new();
        };
        let (is_in, name) = (room.is_in, room.name.clone());
        let network = self.places[spot.place].network.id.clone();
        self.close(spot);
        if is_in { vec![send_line(&network, "PART", &[&name])] } else { Vec::new() }
    }

    pub fn connect(&mut self, place: usize) -> Vec<Command> {
        let Some(place) = self.places.get(place).filter(|place| !place.is_on()) else {
            return Vec::new();
        };
        vec![Command::Chat { action: ChatAction::Connect { network: place.network.clone() } }]
    }

    pub fn disconnect(&mut self, at: usize, words: &str) -> Vec<Command> {
        let Some(place) = self.places.get(at) else { return Vec::new() };
        let network = place.network.id.clone();
        self.go_out(at);
        let words = if words.is_empty() { GOODBYE } else { words }.into();
        vec![Command::Chat { action: ChatAction::Leave { network, words } }]
    }

    pub fn list_channels(&mut self) -> Vec<Command> {
        let Some(place) = self.place_mut().filter(|place| place.is_on()) else {
            return Vec::new();
        };
        let network = place.network.id.clone();
        let is_large = place.traits.can_ask_for_size && place.channels > MANY_CHANNELS;
        place.finding.begin();
        self.page = Page::Find;
        let params: &[&str] = if is_large { &[">4"] } else { &[] };
        vec![send_line(&network, "LIST", params)]
    }
}

/// Such lines are not kept for the key Up, because the next person at this computer could press it.
fn can_have_password(text: &str) -> bool {
    let Some(order) = text.strip_prefix('/') else { return false };
    let mut words = order.split(' ');
    match words.next().unwrap_or_default().to_lowercase().as_str() {
        "ns" | "cs" | "raw" | "quote" | "nick" => true,
        "join" | "j" => words.count() > 1,
        _ => words.next().is_some_and(is_service),
    }
}
