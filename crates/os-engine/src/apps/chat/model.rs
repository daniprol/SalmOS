//! What the app knows: the networks of the person, the conversations there, and where they are
//! looking.

use std::collections::{BTreeMap, BTreeSet};

use os_core::Network;
use os_core::ui::{ChatKind, ChatLine};

use super::find::Finding;
use super::people::{Traits, tone};
use super::room::{Line, Room, RoomKind};
use super::setup::Form;
use super::typing::Typing;
use crate::lua::local_times;

/// How many moments have their words in memory.
const MAX_TIMES: usize = 2000;

#[derive(Default)]
pub struct Model {
    pub places: Vec<Place>,
    pub at: Spot,
    pub page: Page,
    /// Nicks that the person doesn't want to hear, in small letters.
    pub ignored: Vec<String>,
    /// Who came and went is not shown.
    pub hides_comings: bool,
    pub hides_people: bool,
    /// The nick that is selected among the people.
    pub picked: Option<String>,
    pub typing: Typing,
    /// The window is the one that the person looks at.
    pub is_front: bool,
    /// The names of the passwords that are kept, and where.
    pub secrets: Vec<String>,
    pub keys_go_to: String,
    pub has_brain: bool,
    /// The day and the time of day of a moment, by its minute.
    pub times: BTreeMap<u64, (String, String)>,
}

/// A network, and a conversation there by its place in the list. The first one is the server's.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Spot {
    pub place: usize,
    pub room: usize,
}

#[derive(Default)]
pub enum Page {
    #[default]
    Talk,
    Setup(Box<Form>),
    /// The channels of a network.
    Find,
}

pub struct Place {
    pub network: Network,
    /// Connects when the window opens.
    pub starts: bool,
    pub link: LinkState,
    /// Who the person is there now.
    pub nick: String,
    pub abilities: Vec<String>,
    pub traits: Traits,
    pub rooms: Vec<Room>,
    pub finding: Finding,
    /// How many channels there are, as far as the server said.
    pub channels: usize,
    /// The passwords of channels, for coming back after a break. Never stored.
    pub keys: BTreeMap<String, String>,
    /// Channels that the person asked for just now, so they come to the front.
    pub asked: BTreeSet<String>,
    /// The open groups of older messages that the server is sending.
    pub old: BTreeSet<String>,
    /// When a program of somebody else got its last answer.
    pub answered_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum LinkState {
    #[default]
    Off,
    Connecting,
    On,
    /// It tries again by itself.
    Waiting(String),
    Failed(String),
}

impl Place {
    pub fn new(network: Network, starts: bool) -> Place {
        Place {
            rooms: vec![Room::new(&network.name, RoomKind::Server)],
            nick: network.nick.clone(),
            network,
            starts,
            link: LinkState::Off,
            abilities: Vec::new(),
            traits: Traits::default(),
            finding: Finding::default(),
            channels: 0,
            keys: BTreeMap::new(),
            asked: BTreeSet::new(),
            old: BTreeSet::new(),
            answered_ms: 0,
        }
    }

    pub fn is_on(&self) -> bool {
        self.link == LinkState::On
    }

    pub fn find(&self, name: &str) -> Option<usize> {
        let is_it =
            |room: &Room| room.kind != RoomKind::Server && self.traits.is_same(&room.name, name);
        self.rooms.iter().position(is_it)
    }

    /// The conversation with this name, which begins now if there is none. Channels come before
    /// people.
    pub fn open(&mut self, name: &str) -> usize {
        if let Some(room) = self.find(name) {
            return room;
        }
        let kind = if self.traits.is_channel(name) { RoomKind::Channel } else { RoomKind::Private };
        let end = match kind {
            RoomKind::Private => self.rooms.len(),
            _ => self.rooms.iter().take_while(|room| room.kind != RoomKind::Private).count(),
        };
        self.rooms.insert(end, Room::new(name, kind));
        end
    }

    pub fn can(&self, ability: &str) -> bool {
        self.abilities.iter().any(|it| it == ability)
    }
}

impl Model {
    pub fn place_of(&self, network: &str) -> Option<usize> {
        self.places.iter().position(|place| place.network.id == network)
    }

    pub fn place(&self) -> Option<&Place> {
        self.places.get(self.at.place)
    }

    pub fn place_mut(&mut self) -> Option<&mut Place> {
        self.places.get_mut(self.at.place)
    }

    pub fn room(&self) -> Option<&Room> {
        self.place()?.rooms.get(self.at.room)
    }

    pub fn room_mut(&mut self) -> Option<&mut Room> {
        let Spot { place, room } = self.at;
        self.places.get_mut(place)?.rooms.get_mut(room)
    }

    /// Every conversation, in the order of the list at the left.
    pub fn spots(&self) -> Vec<Spot> {
        let of_place = |(place, it): (usize, &Place)| {
            (0..it.rooms.len()).map(move |room| Spot { place, room })
        };
        self.places.iter().enumerate().flat_map(of_place).collect()
    }

    pub fn go(&mut self, spot: Spot) {
        if spot != self.at || !matches!(self.page, Page::Talk) {
            self.typing.forget();
            self.picked = None;
            if spot != self.at
                && let Some(room) = self.room_mut()
            {
                room.leave();
            }
        }
        (self.at, self.page) = (spot, Page::Talk);
        self.look();
    }

    /// What is on the screen now counts as read.
    pub fn look(&mut self) {
        if self.is_front
            && matches!(self.page, Page::Talk)
            && let Some(room) = self.room_mut()
        {
            room.see();
        }
    }

    /// Begins or finds a conversation. What the person looks at stays where it is.
    pub fn open(&mut self, place: usize, name: &str) -> Spot {
        let known = self.places[place].rooms.len();
        let room = self.places[place].open(name);
        let is_new = self.places[place].rooms.len() > known;
        if is_new && self.at.place == place && self.at.room >= room {
            self.at.room += 1;
        }
        Spot { place, room }
    }

    /// Takes a conversation away. The person sees the one above it instead.
    pub fn close(&mut self, spot: Spot) {
        self.places[spot.place].rooms.remove(spot.room);
        if self.at.place == spot.place && self.at.room >= spot.room {
            let is_it = self.at == spot;
            self.at.room = self.at.room.saturating_sub(1);
            if is_it {
                self.typing.forget();
                self.picked = None;
                self.look();
            }
        }
    }

    pub fn add(&mut self, spot: Spot, line: Line) {
        let is_seen = self.is_front && self.at == spot && matches!(self.page, Page::Talk);
        self.places[spot.place].rooms[spot.room].add(line, is_seen);
    }

    /// News from the app or the server, such as why something did not work.
    pub fn note(&mut self, spot: Spot, at_ms: u64, kind: ChatKind, text: String) {
        let (day, time) = self.words_for(at_ms);
        let shown = ChatLine { time, text, kind, ..ChatLine::default() };
        self.add(spot, Line { day, shown, coming: None });
    }

    /// The same where the person is.
    pub fn answer(&mut self, kind: ChatKind, text: String) {
        if self.room().is_some() {
            self.note(self.at, 0, kind, text);
        }
    }

    pub fn tone_of(&self, place: usize, nick: &str) -> u32 {
        tone(&self.places[place].traits.fold(nick))
    }

    /// The day and the time of a moment, where the person is. Nothing for 0.
    pub fn words_for(&mut self, at_ms: u64) -> (String, String) {
        let minute = at_ms / 60_000;
        if minute == 0 {
            return Default::default();
        }
        if let Some(known) = self.times.get(&minute) {
            return known.clone();
        }
        let words = local_times(&[at_ms]).ok().and_then(|times| times.into_iter().next());
        let words = words.as_deref().and_then(|time| time.split_once(' ')).unwrap_or_default();
        let words = (words.0.to_string(), words.1.to_string());
        if self.times.len() >= MAX_TIMES {
            self.times.clear();
        }
        self.times.insert(minute, words.clone());
        words
    }

    /// How many messages wait that are for the person.
    pub fn calls(&self) -> usize {
        self.places.iter().flat_map(|place| &place.rooms).map(|room| room.calls).sum()
    }

    /// Whether the password of a network is kept on this computer.
    pub fn has_key(&self, network: &Network) -> bool {
        self.secrets.contains(&network.key_name())
    }
}
