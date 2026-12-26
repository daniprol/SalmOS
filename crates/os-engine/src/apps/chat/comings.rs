//! Who comes and goes in a channel, under which nick, and with which rights.

use os_core::ui::{ChatKind, ChatLine};
use os_core::{Command, IrcLine, tr_with};

use super::letters::read;
use super::model::{Model, Spot};
use super::orders::send_line;
use super::people::Person;
use super::room::{Coming, Line, RoomKind};

/// How many older messages to ask for.
const OLDER: &str = "50";

impl Model {
    /// The person is in a channel now.
    pub fn come_in(&mut self, place: usize, name: &str, at_ms: u64) -> Vec<Command> {
        let spot = self.open(place, name);
        let it = &mut self.places[place];
        let has_older = it.can("chathistory") || it.can("draft/chathistory");
        let is_asked = it.asked.remove(&it.traits.fold(name));
        let room = &mut it.rooms[spot.room];
        (room.is_in, room.is_wanted) = (true, true);
        room.people.clear();
        let mut commands = Vec::new();
        if has_older {
            let since = match &room.last_id {
                Some(id) => format!("msgid={id}"),
                None => "*".into(),
            };
            let params = ["LATEST", name, &since, OLDER];
            commands.push(send_line(&it.network.id, "CHATHISTORY", &params));
        } else {
            let text = tr_with("You are in {channel} now", &[("channel", &name)]);
            self.note(spot, at_ms, ChatKind::News, text);
        }
        if is_asked {
            self.go(spot);
        }
        commands
    }

    pub fn somebody_came(&mut self, place: usize, line: &IrcLine, at_ms: u64) {
        let Some(room) = self.places[place].find(line.param(0)) else { return };
        let person = Person { nick: line.nick().into(), signs: String::new() };
        let it = &mut self.places[place];
        let people = &mut it.rooms[room].people;
        people.retain(|known| !it.traits.is_same(&known.nick, &person.nick));
        people.push(person);
        it.traits.sort(people);
        let text = tr_with("{who} came", &[("who", &line.nick())]);
        self.note_coming(Spot { place, room }, Coming::Came, line.nick(), text, at_ms);
    }

    /// Does nothing when they were not there.
    pub fn somebody_went(&mut self, spot: Spot, nick: &str, at_ms: u64) {
        let place = &mut self.places[spot.place];
        let room = &mut place.rooms[spot.room];
        let before = room.people.len();
        room.people.retain(|person| !place.traits.is_same(&person.nick, nick));
        let is_partner = room.kind == RoomKind::Private && place.traits.is_same(&room.name, nick);
        if room.people.len() < before || is_partner {
            let text = tr_with("{who} left", &[("who", &nick)]);
            self.note_coming(spot, Coming::Went, nick, text, at_ms);
        }
    }

    fn note_coming(&mut self, spot: Spot, coming: Coming, nick: &str, text: String, at_ms: u64) {
        let (day, time) = self.words_for(at_ms);
        let shown = ChatLine { time, text, kind: ChatKind::News, ..ChatLine::default() };
        self.add(spot, Line { day, shown, coming: Some((coming, nick.into())) });
    }

    pub fn somebody_was_thrown_out(&mut self, place: usize, line: &IrcLine, at_ms: u64) {
        let Some(room) = self.places[place].find(line.param(0)) else { return };
        let (by, who, spot) = (line.nick(), line.param(1), Spot { place, room });
        let (reason, _) = read(line.param(2));
        let it = &mut self.places[place];
        let is_person = it.traits.is_same(who, &it.nick);
        let (kind, text) = if is_person {
            it.rooms[room].go_out();
            it.rooms[room].is_wanted = false;
            (
                ChatKind::Problem,
                tr_with("{by} threw you out: {reason}", &[("by", &by), ("reason", &reason)]),
            )
        } else {
            it.rooms[room].people.retain(|person| !it.traits.is_same(&person.nick, who));
            let values: [(&str, &dyn std::fmt::Display); 3] =
                [("by", &by), ("who", &who), ("reason", &reason)];
            (ChatKind::News, tr_with("{by} threw {who} out: {reason}", &values))
        };
        self.note(spot, at_ms, kind, text);
    }

    pub fn somebody_has_a_new_nick(&mut self, place: usize, line: &IrcLine, at_ms: u64, own: bool) {
        let (old, new) = (line.nick(), line.param(0));
        if own {
            self.places[place].nick = new.into();
        }
        let is_known = self.places[place].find(new).is_some();
        for room in 0..self.places[place].rooms.len() {
            let it = &mut self.places[place];
            let is_same = |name: &str| it.traits.is_same(name, old);
            let conversation = &mut it.rooms[room];
            let is_partner = conversation.kind == RoomKind::Private && is_same(&conversation.name);
            if is_partner && !is_known {
                conversation.name = new.into();
            }
            let person = conversation.people.iter_mut().find(|person| is_same(&person.nick));
            let was_there = person.map(|person| person.nick = new.into()).is_some();
            if !was_there && !is_partner {
                continue;
            }
            it.traits.sort(&mut conversation.people);
            if own || !self.hides_comings {
                let text = tr_with("{old} is now {new}", &[("old", &old), ("new", &new)]);
                self.note(Spot { place, room }, at_ms, ChatKind::News, text);
            }
        }
        if own {
            let text = tr_with("You are {nick} now", &[("nick", &new)]);
            self.note(Spot { place, room: 0 }, at_ms, ChatKind::News, text);
        }
    }

    pub fn rights_changed(&mut self, place: usize, line: &IrcLine, at_ms: u64) {
        let Some(room) = self.places[place].find(line.param(0)) else { return };
        let it = &mut self.places[place];
        let mut values = line.params.iter().skip(2);
        let mut is_set = true;
        for mode in line.param(1).chars() {
            match mode {
                '+' | '-' => is_set = mode == '+',
                mode => {
                    let value = it.traits.has_value(mode, is_set).then(|| values.next()).flatten();
                    let Some((sign, nick)) = it.traits.sign_of(mode).zip(value) else { continue };
                    let mut people = it.rooms[room].people.iter_mut();
                    if let Some(person) = people.find(|it_| it.traits.is_same(&it_.nick, nick)) {
                        it.traits.change(person, sign, is_set);
                    }
                }
            }
        }
        it.traits.sort(&mut it.rooms[room].people);
        let change = line.params[1..].join(" ");
        let text = tr_with("{who} set {change}", &[("who", &line.nick()), ("change", &change)]);
        self.note(Spot { place, room }, at_ms, ChatKind::News, text);
    }
}
