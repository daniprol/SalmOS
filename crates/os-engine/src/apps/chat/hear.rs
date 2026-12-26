//! What the lines of a server mean for the conversations. The lines with a number are in `numbers`.
//!
//! All of it is from strangers. It becomes text on the screen, and never the name of a message.

use os_core::ui::{ChatKind, ChatLine};
use os_core::{ChatNews, Command, IrcLine, tr_with};
use serde::Deserialize;
use serde_json::Value;

use super::letters::{mentions, moment, read};
use super::model::{LinkState, Model, Spot};
use super::orders::send_line;
use super::room::Line;

/// A program of somebody else gets no more than one answer in this time.
const BETWEEN_ANSWERS_MS: u64 = 5_000;
/// So many channels fit into one line.
const TOGETHER: usize = 10;

/// Who tells about them, on servers such as Ergo.
const OLD_COMINGS: &str = "HistServ";

/// Somebody said or did something.
struct Heard<'a> {
    who: &'a str,
    /// With the control letters in it.
    words: &'a str,
    kind: ChatKind,
    at_ms: u64,
    own: bool,
    calls: bool,
    /// From before the person came.
    is_old: bool,
}

impl Model {
    /// Something happened in a network.
    pub fn take_news(&mut self, payload: &Value) -> Vec<Command> {
        let network = payload["network"].as_str().unwrap_or_default();
        let at_ms = payload["at_ms"].as_u64().unwrap_or_default();
        let (Some(place), Ok(news)) = (self.place_of(network), ChatNews::deserialize(payload))
        else {
            return Vec::new();
        };
        match news {
            ChatNews::Connecting => self.places[place].link = LinkState::Connecting,
            ChatNews::Ready { nick, abilities } => return self.enter(place, nick, abilities),
            ChatNews::Lines { lines, .. } => {
                let mut commands = Vec::new();
                for line in lines.iter().filter_map(|line| IrcLine::parse(line)) {
                    commands.extend(self.hear(place, &line, at_ms));
                }
                return commands;
            }
            ChatNews::Lost { reason, again_in_s } => {
                self.go_out(place);
                let (reason, _) = read(&reason);
                self.note(Spot { place, room: 0 }, at_ms, ChatKind::Problem, reason.clone());
                self.places[place].link = match again_in_s {
                    Some(_) => LinkState::Waiting(reason),
                    None => LinkState::Failed(reason),
                };
            }
        }
        Vec::new()
    }

    /// The person is in no channel of this network any more.
    pub fn go_out(&mut self, place: usize) {
        let place = &mut self.places[place];
        place.rooms.iter_mut().for_each(|room| room.go_out());
        (place.asked, place.old) = Default::default();
        place.link = LinkState::Off;
    }

    /// The server let the person in. They come back to all channels where they were.
    fn enter(&mut self, place: usize, nick: String, abilities: Vec<String>) -> Vec<Command> {
        let place = &mut self.places[place];
        (place.nick, place.abilities, place.link) = (nick, abilities, LinkState::On);
        let key = |name: &str| place.keys.get(&place.traits.fold(name)).cloned();
        let wanted = place.rooms.iter().filter(|room| room.is_wanted);
        let mut wanted: Vec<(&str, Option<String>)> =
            wanted.map(|room| (room.name.as_str(), key(&room.name))).collect();
        // The passwords belong to the first names.
        wanted.sort_by_key(|(_, key)| key.is_none());
        let joins = wanted.chunks(TOGETHER).map(|some| {
            let names: Vec<&str> = some.iter().map(|(name, _)| *name).collect();
            let keys: Vec<&str> = some.iter().filter_map(|(_, key)| key.as_deref()).collect();
            let (names, keys) = (names.join(","), keys.join(","));
            let params: &[&str] = if keys.is_empty() { &[&names] } else { &[&names, &keys] };
            send_line(&place.network.id, "JOIN", params)
        });
        joins.collect()
    }

    fn hear(&mut self, place: usize, line: &IrcLine, at_ms: u64) -> Vec<Command> {
        let at_ms = line.tag("time").and_then(moment).unwrap_or(at_ms);
        if let Ok(number) = line.command.parse::<u16>() {
            return self.hear_number(place, number, line, at_ms);
        }
        let own = self.places[place].traits.is_same(line.nick(), &self.places[place].nick);
        match line.command.as_str() {
            "PRIVMSG" | "NOTICE" => return self.hear_words(place, line, at_ms, own),
            "JOIN" if own => return self.come_in(place, line.param(0), at_ms),
            "JOIN" => self.somebody_came(place, line, at_ms),
            "PART" if own => {
                // The person closed it already, unless the server sent them out.
                if let Some(room) = self.places[place].find(line.param(0)) {
                    self.places[place].rooms[room].go_out();
                    self.places[place].rooms[room].is_wanted = false;
                }
            }
            "PART" => {
                if let Some(room) = self.places[place].find(line.param(0)) {
                    self.somebody_went(Spot { place, room }, line.nick(), at_ms);
                }
            }
            "QUIT" => {
                for room in 0..self.places[place].rooms.len() {
                    self.somebody_went(Spot { place, room }, line.nick(), at_ms);
                }
            }
            "KICK" => self.somebody_was_thrown_out(place, line, at_ms),
            "NICK" => self.somebody_has_a_new_nick(place, line, at_ms, own),
            "MODE" => self.rights_changed(place, line, at_ms),
            "TOPIC" => {
                if let Some(room) = self.places[place].find(line.param(0)) {
                    let (topic, _) = read(line.last());
                    let text = tr_with(
                        "{who} set the topic: {topic}",
                        &[("who", &line.nick()), ("topic", &topic)],
                    );
                    self.places[place].rooms[room].topic = topic;
                    self.note(Spot { place, room }, at_ms, ChatKind::News, text);
                }
            }
            "INVITE" if !own => {
                let (who, channel) = (line.nick(), line.last());
                if !self.is_ignored(place, who) {
                    let text = tr_with(
                        "{who} invites you to {channel}. To go there, write /join {channel}",
                        &[("who", &who), ("channel", &channel)],
                    );
                    self.note(self.here(place), at_ms, ChatKind::News, text);
                }
            }
            "BATCH" => {
                let name = line.param(0);
                let old = &mut self.places[place].old;
                if let Some(name) = name.strip_prefix('-') {
                    old.remove(name);
                } else if line.param(1).ends_with("chathistory") {
                    old.insert(name.trim_start_matches('+').into());
                }
            }
            "FAIL" | "WARN" => {
                let text = read(line.last()).0;
                self.note(self.here(place), at_ms, ChatKind::Problem, text);
            }
            // Nobody needs to see these.
            _ => {}
        }
        Vec::new()
    }

    /// Where the person sees an answer of this network: where they are, or among the words of the
    /// server.
    pub fn here(&self, place: usize) -> Spot {
        if self.at.place == place { self.at } else { Spot { place, room: 0 } }
    }

    pub fn is_ignored(&self, place: usize, nick: &str) -> bool {
        let nick = self.places[place].traits.fold(nick);
        self.ignored.contains(&nick)
    }

    fn hear_words(&mut self, at: usize, line: &IrcLine, at_ms: u64, own: bool) -> Vec<Command> {
        let place = &self.places[at];
        let (who, words) = (line.nick(), line.last());
        let is_old = line.tag("batch").is_some_and(|batch| place.old.contains(batch));
        // Some servers put old comings and goings into the mouth of a program.
        let is_old_coming = is_old && who == OLD_COMINGS;
        if is_old_coming || !own && self.is_ignored(at, who) {
            return Vec::new();
        }
        let is_notice = line.command == "NOTICE";
        let (kind, words) = match words.strip_prefix('\u{1}').map(|it| it.trim_end_matches('\u{1}'))
        {
            Some(order) => match order.split_once(' ') {
                Some(("ACTION", words)) => (ChatKind::Did, words),
                _ if is_notice || own || is_old => return Vec::new(),
                _ => return self.answer_program(at, who, order, at_ms),
            },
            None if is_notice => (ChatKind::Notice, words),
            None => (ChatKind::Said, words),
        };
        let target = place.traits.without_signs(line.param(0));
        let is_channel = place.traits.is_channel(target);
        let spot = match place.find(if is_channel || own { target } else { who }) {
            Some(room) => Spot { place: at, room },
            None if is_channel => return Vec::new(),
            // The server itself, before and after the person came in.
            None if !line.source.contains('!') => Spot { place: at, room: 0 },
            None if is_notice => self.here(at),
            None => self.open(at, if own { target } else { who }),
        };
        let calls = is_channel && !own && !is_old && mentions(words, &place_nick(self, at));
        self.say(spot, Heard { who, words, kind, at_ms, own, calls, is_old });
        if let Some(id) = line.tag("msgid") {
            self.places[at].rooms[spot.room].last_id = Some(id.into());
        }
        Vec::new()
    }

    fn say(&mut self, spot: Spot, heard: Heard) {
        let Heard { who, kind, at_ms, own, calls, is_old, .. } = heard;
        let (text, marks) = read(heard.words);
        let (day, time) = self.words_for(at_ms);
        let tone = self.tone_of(spot.place, who);
        let shown = ChatLine { time, who: who.into(), text, kind, tone, own, calls, marks };
        let line = Line { day, shown, coming: None };
        if is_old {
            self.places[spot.place].rooms[spot.room].add(line, true);
        } else {
            self.add(spot, line);
        }
    }

    /// What the person or their agent said reached the server.
    pub fn take_said(&mut self, payload: &Value) {
        let text = |name: &str| payload[name].as_str().unwrap_or_default().to_string();
        let Some(place) = self.place_of(&text("network")) else { return };
        let to = text("to");
        let is_secret = super::people::is_service(&to);
        let spot = match self.places[place].find(&to) {
            Some(room) => Spot { place, room },
            None if is_secret => self.here(place),
            None => self.open(place, &to),
        };
        let kind = match payload["kind"].as_str() {
            Some("action") => ChatKind::Did,
            Some("notice") => ChatKind::Notice,
            _ => ChatKind::Said,
        };
        let nick = place_nick(self, place);
        let at_ms = payload["at_ms"].as_u64().unwrap_or_default();
        for words in payload["lines"].as_array().into_iter().flatten().filter_map(Value::as_str) {
            let words = if is_secret { hidden(&to, words) } else { words.into() };
            let heard = Heard {
                who: &nick,
                words: &words,
                kind,
                at_ms,
                own: true,
                calls: false,
                is_old: false,
            };
            self.say(spot, heard);
        }
    }

    /// Other programs ask who this is. They hear the name, and nothing about the computer.
    fn answer_program(&mut self, place: usize, who: &str, order: &str, at_ms: u64) -> Vec<Command> {
        let place = &mut self.places[place];
        if at_ms < place.answered_ms + BETWEEN_ANSWERS_MS {
            return Vec::new();
        }
        let answer = match order.split(' ').next() {
            Some("VERSION") => "\u{1}VERSION SalmIRC\u{1}".to_string(),
            Some("PING") if order.len() < 100 => format!("\u{1}{order}\u{1}"),
            _ => return Vec::new(),
        };
        place.answered_ms = at_ms;
        vec![send_line(&place.network.id, "NOTICE", &[who, &answer])]
    }
}

fn place_nick(model: &Model, place: usize) -> String {
    model.places[place].nick.clone()
}

/// The words for a program that looks after nicks. All but the first one can be a password.
fn hidden(to: &str, words: &str) -> String {
    let (order, rest) = words.split_once(' ').unwrap_or((words, ""));
    let rest = if rest.is_empty() { "" } else { " ********" };
    tr_with("To {name}: {words}", &[("name", &to), ("words", &format!("{order}{rest}"))])
}
