//! What the window shows: the networks and their conversations at the left, the chosen one in the
//! middle, and who is in it at the right.

use os_core::{ButtonKind, IconName, TextStyle, Tone, UiNode, tr, tr_with};

use super::model::{LinkState, Model, Page, Place, Spot};
use super::room::{Room, RoomKind};
use crate::apps::widgets::{button, column, dim, input, page, row, spaced, split, text};

/// What the menu of a conversation can do.
#[derive(Clone, Copy, PartialEq)]
pub enum Act {
    Channels,
    Leave,
    Comings,
    People,
    Settings,
    Connect,
    Disconnect,
    Orders,
    /// A line between the others.
    Nothing,
}

impl Model {
    pub fn view(&self) -> UiNode {
        let tools = match (&self.page, self.place().zip(self.room())) {
            (Page::Find, Some((place, _))) => vec![place.finding.tools(&place.network.name)],
            (Page::Talk, Some((place, room))) => vec![self.toolbar(place, room)],
            _ => Vec::new(),
        };
        let content = match (&self.page, self.place().zip(self.room())) {
            (Page::Setup(form), _) => self.view_setup(form),
            (Page::Find, _) => self.view_channels(),
            (Page::Talk, Some((place, room))) => self.view_talk(place, room),
            (Page::Talk, None) => dim(""),
        };
        let content =
            if self.places.is_empty() { content } else { split(0.21, self.sidebar(), content) };
        page("SalmIRC", 960, 600, tools.into_iter().chain([content]).collect())
    }

    fn sidebar(&self) -> UiNode {
        let spots = self.spots();
        let of =
            |spot: &Spot| (&self.places[spot.place], &self.places[spot.place].rooms[spot.room]);
        let names = spots.iter().map(|spot| {
            let (_, room) = of(spot);
            // The icon is a `#` already.
            let name = room.name.strip_prefix('#').filter(|_| room.kind == RoomKind::Channel);
            name.unwrap_or(&room.name).to_string()
        });
        let icons = spots.iter().map(|spot| match of(spot).1.kind {
            RoomKind::Server => IconName::Globe,
            RoomKind::Channel => IconName::Hash,
            RoomKind::Private => IconName::Chat,
        });
        let notes = spots.iter().map(|spot| match of(spot) {
            (place, room) if room.kind == RoomKind::Server && !place.is_on() => match place.link {
                LinkState::Connecting | LinkState::Waiting(_) => "…".into(),
                _ => tr("off").into(),
            },
            (_, room) => room.note(),
        });
        let is_talk = !matches!(self.page, Page::Setup(_));
        let list = UiNode::List {
            depths: Vec::new(),
            selected: None,
            drops: Vec::new(),
            gives: Vec::new(),
            id: "pick".into(),
            items: names.collect(),
            icons: icons.collect(),
            notes: notes.collect(),
            selected_index: spots.iter().position(|spot| *spot == self.at).filter(|_| is_talk),
            tones: Vec::new(),
        };
        let add = UiNode::Button {
            id: "add".into(),
            label: tr("Add a network").into(),
            kind: ButtonKind::Plain,
            disabled: false,
            icon: Some(IconName::Plus),
            tip: String::new(),
            active: false,
            tone: Tone::Neutral,
        };
        column(vec![list, add])
    }

    fn view_talk(&self, place: &Place, room: &Room) -> UiNode {
        let mut middle =
            vec![UiNode::ChatLog { id: "log".into(), lines: room.shown(self.hides_comings) }];
        middle.extend(state_of(place, room));
        if room.asks_agent {
            middle.push(self.agent_question(place, room));
        }
        middle.extend(line_to_write(place, room));
        let middle = spaced(6, middle);
        let has_people = room.kind == RoomKind::Channel && room.is_in && !self.hides_people;
        if has_people { split(0.78, middle, self.view_people(room)) } else { middle }
    }

    fn toolbar(&self, place: &Place, room: &Room) -> UiNode {
        let about = match room.kind {
            RoomKind::Server => format!("{}:{}", place.network.host, place.network.port),
            RoomKind::Private => tr_with("on {network}", &[("network", &place.network.name)]),
            RoomKind::Channel => room.topic.clone(),
        };
        let mut parts = vec![text(room.name.clone(), TextStyle::Strong), dim(about)];
        if room.kind == RoomKind::Channel && room.is_in {
            parts.push(UiNode::Button {
                id: "show_people".into(),
                label: room.people.len().to_string(),
                kind: ButtonKind::Plain,
                disabled: false,
                icon: Some(IconName::Users),
                tip: tr("Who is here").into(),
                active: !self.hides_people,
                tone: Tone::Neutral,
            });
        }
        if room.kind != RoomKind::Server && self.from_os.has_brain {
            if room.has_agent {
                parts.push(button("catch_up", tr("What did I miss?"), !room.lines.is_empty()));
            }
            parts.push(UiNode::Button {
                id: "agent".into(),
                label: String::new(),
                kind: ButtonKind::Plain,
                disabled: false,
                icon: Some(IconName::Agent),
                tip: if room.has_agent {
                    tr("The agent can read here. Press to stop that").into()
                } else {
                    tr("The agent can't read here").into()
                },
                active: room.has_agent,
                tone: Tone::Neutral,
            });
        }
        let acts = self.acts();
        parts.push(UiNode::Menu {
            id: "menu".into(),
            label: "…".into(),
            items: acts.iter().map(|act| self.act_in_words(*act)).collect(),
            icons: Vec::new(),
        });
        row(parts)
    }

    /// The menu for the conversation that is on the screen.
    pub fn acts(&self) -> Vec<Act> {
        let Some((place, room)) = self.place().zip(self.room()) else { return Vec::new() };
        let mut acts = Vec::new();
        if place.is_on() {
            acts.push(Act::Channels);
        }
        if room.kind == RoomKind::Channel {
            acts.extend([Act::Comings, Act::People]);
        }
        if room.kind != RoomKind::Server {
            acts.push(Act::Leave);
        }
        acts.extend((!acts.is_empty()).then_some(Act::Nothing));
        let is_off = matches!(place.link, LinkState::Off | LinkState::Failed(_));
        acts.push(if is_off { Act::Connect } else { Act::Disconnect });
        acts.extend([Act::Settings, Act::Nothing, Act::Orders]);
        acts
    }

    fn act_in_words(&self, act: Act) -> String {
        let network = self.place().map_or("", |place| place.network.name.as_str());
        let is_channel = self.room().is_some_and(|room| room.kind == RoomKind::Channel);
        let of_network = |text| tr_with(text, &[("network", &network)]);
        match act {
            Act::Channels => tr("All channels").into(),
            Act::Leave if is_channel => tr("Leave this channel").into(),
            Act::Leave => tr("Close this chat").into(),
            Act::Comings if self.hides_comings => tr("Show who comes and goes").into(),
            Act::Comings => tr("Hide who comes and goes").into(),
            Act::People if self.hides_people => tr("Show the people").into(),
            Act::People => tr("Hide the people").into(),
            Act::Settings => of_network("Settings of {network}"),
            Act::Connect => of_network("Connect to {network}"),
            Act::Disconnect => of_network("Disconnect from {network}"),
            Act::Orders => tr("Show all orders").into(),
            Act::Nothing => "-".into(),
        }
    }

    fn view_people(&self, room: &Room) -> UiNode {
        let items = room.people.iter().map(|person| {
            let sign = person.signs.chars().next().map(String::from).unwrap_or_default();
            format!("{sign}{}", person.nick)
        });
        let picked = self.picked.as_deref();
        let list = UiNode::List {
            depths: Vec::new(),
            selected: None,
            drops: Vec::new(),
            gives: Vec::new(),
            id: "people".into(),
            items: items.collect(),
            icons: Vec::new(),
            notes: Vec::new(),
            selected_index: room.people.iter().position(|it| Some(it.nick.as_str()) == picked),
            tones: Vec::new(),
        };
        match picked {
            None => list,
            Some(nick) => {
                let is_ignored = self.is_ignored(self.at.place, nick);
                let ignore = if is_ignored { tr("Hear again") } else { tr("Ignore") };
                column(vec![
                    list,
                    row(vec![
                        UiNode::icon_button(
                            "private",
                            IconName::Chat,
                            tr("Write in private"),
                            true,
                        ),
                        UiNode::icon_button("who_is", IconName::Info, tr("Who is it?"), true),
                        UiNode::icon_button("ignore", IconName::Stop, ignore, true),
                    ]),
                ])
            }
        }
    }
}

/// Why nothing happens, with what the person can do about it.
fn state_of(place: &Place, room: &Room) -> Option<UiNode> {
    let (what, id, label) = match &place.link {
        LinkState::On if room.kind == RoomKind::Channel && !room.is_in => (
            tr_with("You are not in {name}", &[("name", &room.name)]),
            "rejoin",
            tr("Go there again"),
        ),
        LinkState::On => return None,
        LinkState::Connecting => {
            let network = &place.network.name;
            let what = tr_with("Connecting to {network}…", &[("network", network)]);
            (what, "disconnect", tr("Cancel"))
        }
        LinkState::Waiting(reason) => (
            tr_with("{reason}. SalmIRC tries again soon", &[("reason", reason)]),
            "connect",
            tr("Try now"),
        ),
        LinkState::Failed(reason) => (reason.clone(), "connect", tr("Try again")),
        LinkState::Off => (tr("You are not connected").into(), "connect", tr("Connect")),
    };
    let mut parts = vec![dim(what)];
    if matches!(place.link, LinkState::Failed(_)) {
        // The reason can be a wrong password or a nick that is not free.
        parts.push(UiNode::button("change", tr("Settings"), ButtonKind::Normal));
    }
    parts.push(UiNode::button(id, label, ButtonKind::Normal));
    Some(row(parts))
}

fn line_to_write(place: &Place, room: &Room) -> Option<UiNode> {
    if room.kind == RoomKind::Server {
        // Here the person has nobody to talk to yet.
        return place.is_on().then(|| {
            row(vec![
                line(&room.draft, tr("/join #channel, or /help for all orders")),
                UiNode::button("list", tr("All channels"), ButtonKind::Primary),
            ])
        });
    }
    let example = tr_with("Write as {nick}", &[("nick", &place.nick)]);
    Some(line(&room.draft, &example))
}

fn line(value: &str, example: &str) -> UiNode {
    let mut line = input("say", value, example);
    if let UiNode::Input { keys, .. } = &mut line {
        *keys = true;
    }
    line
}
