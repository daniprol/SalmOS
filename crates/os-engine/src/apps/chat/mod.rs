//! SalmIRC: talk to people on IRC networks, as in the old days, with the comfort of today.
//!
//! An adapter keeps the connections, see [`os_core::ChatConnect`], and tells this app every line of a
//! server as news. All conversations live only in this window: nothing of them is stored, and the
//! history knows only that something happened.
//!
//! - `model`, `room`, `people`, `kept`: what the app knows, and what of it stays.
//! - `hear`, `comings`, `numbers`, `letters`: what the lines of a server mean.
//! - `orders`, `typing`: what the person writes.
//! - `setup`, `nets`, `find`: networks and channels to choose from.
//! - `agent`: what the agent may see.

mod agent;
mod comings;
mod find;
mod hear;
mod kept;
mod letters;
mod model;
mod nets;
mod numbers;
mod orders;
mod people;
mod room;
mod setup;
mod typing;
mod view;

use os_core::{Actor, App, AppState, Capability, Command, Message, OsError, SystemInfo, UiNode};
use serde_json::{Value, json};

use super::widgets::send_to;
use super::{BROWSER_ID, CHAT_ID};
use crate::desktop::DESKTOP_ID;
use kept::REMEMBERED;
use model::{LinkState, Model, Page};
use orders::send_line;
use setup::Form;
use view::Act;

const TITLE: &str = "SalmIRC";

/// What the widgets of the window send.
const MESSAGES: [&str; 15] = [
    "pick",
    "log",
    "say",
    "people",
    "private",
    "who_is",
    "ignore",
    "menu",
    "add",
    "connect",
    "disconnect",
    "rejoin",
    "list",
    "agent",
    "opened",
];

pub struct Chat {
    model: Model,
}

impl Default for Chat {
    fn default() -> Self {
        Chat { model: Model { page: setup::first_page(), ..Model::default() } }
    }
}

impl App for Chat {
    fn id(&self) -> &str {
        CHAT_ID
    }

    fn title(&self) -> &str {
        TITLE
    }

    fn state_json(&self) -> Value {
        self.model.for_agent()
    }

    fn available_messages(&self) -> Vec<String> {
        MESSAGES.iter().chain(&agent::FOR_AGENTS).map(ToString::to_string).collect()
    }

    fn update(&mut self, msg: Message) -> Vec<Command> {
        match &msg.actor {
            Actor::System => self.model.take_from_os(&msg),
            Actor::Agent(_) => self.model.take_from_agent(&msg),
            Actor::Human => self.model.take_from_person(&msg),
            // A guest can talk after the person agreed, and not change who the person is.
            Actor::Remote(_) if self.model.is_for_owner(&msg) => vec![Command::ReportError {
                error: os_core::tr("Only the person at this computer can do that").into(),
            }],
            Actor::Remote(_) => self.model.take_from_person(&msg),
        }
    }

    fn view(&self) -> UiNode {
        self.model.view()
    }

    fn view_for_agent(&self) -> UiNode {
        self.model.view_for_agent()
    }

    /// The code of an agent would see every private word.
    fn apply_lua_patch(&mut self, _lua_code: &str) -> Result<(), OsError> {
        Err(OsError::Denied("SalmIRC has private words in it, so no code can change it".into()))
    }

    fn snapshot(&self) -> AppState {
        AppState { model: json!({}), patches: Vec::new() }
    }

    fn restore(&mut self, state: &AppState) -> Result<(), OsError> {
        self.model.restore(&state.model);
        Ok(())
    }

    /// `Desktop` is for the browser, and for the password of a network that goes away.
    fn capabilities(&self) -> Vec<Capability> {
        vec![Capability::Chat, Capability::Desktop, Capability::AskAgent]
    }

    fn is_private(&self) -> bool {
        true
    }

    fn keeps(&self) -> Value {
        self.model.keeps()
    }

    fn remembers(&self) -> Vec<String> {
        REMEMBERED.map(String::from).to_vec()
    }

    fn news(&self) -> usize {
        self.model.calls()
    }

    fn observe(&mut self, system: &SystemInfo) {
        let model = &mut self.model;
        model.secrets.clone_from(&system.secrets);
        model.has_brain = system.agent.is_some();
        if let Some(setup) = &system.agent_setup {
            model.keys_go_to.clone_from(&setup.keys_go_to);
        }
        // There is one window of this app at most, but its id can have a number.
        model.is_front = system
            .windows
            .iter()
            .any(|window| window.title == TITLE && window.focused && !window.minimized);
        model.look();
    }
}

impl Model {
    /// Only the OS brings news. Anybody else could put words into the mouth of people.
    fn take_from_os(&mut self, msg: &Message) -> Vec<Command> {
        match msg.msg_type.as_str() {
            "opened" => {
                let all = 0..self.places.len();
                let starts: Vec<usize> = all.filter(|at| self.places[*at].starts).collect();
                starts.into_iter().flat_map(|at| self.connect(at)).collect()
            }
            "news" => self.take_news(&msg.payload),
            "chat_said" => {
                self.take_said(&msg.payload);
                Vec::new()
            }
            _ => Vec::new(),
        }
    }

    fn take_from_person(&mut self, msg: &Message) -> Vec<Command> {
        let index = msg.index("index");
        let is_open = msg.payload["open"] == true;
        match msg.msg_type.as_str() {
            "pick" => {
                let spot = index.and_then(|index| self.spots().get(index).copied());
                let Some(spot) = spot else { return Vec::new() };
                self.go(spot);
                let is_off =
                    matches!(self.places[spot.place].link, LinkState::Off | LinkState::Failed(_));
                return if is_open && is_off { self.connect(spot.place) } else { Vec::new() };
            }
            "say" => return self.write(msg),
            "log" => return self.use_log(msg),
            "people" => {
                let person = index.and_then(|index| self.room()?.people.get(index));
                self.picked = person.map(|person| person.nick.clone());
                if is_open {
                    self.talk_in_private();
                }
            }
            "private" => self.talk_in_private(),
            "who_is" => {
                let network = self.place().map(|place| place.network.id.clone());
                let asked = network.zip(self.picked.take());
                return asked
                    .map(|(network, nick)| send_line(&network, "WHOIS", &[&nick]))
                    .into_iter()
                    .collect();
            }
            "ignore" => {
                if let Some(nick) = self.picked.take() {
                    let is_ignored = self.is_ignored(self.at.place, &nick);
                    return self.ignore(&nick, !is_ignored);
                }
            }
            "show_people" => self.hides_people = !self.hides_people,
            "menu" => {
                let act = index.and_then(|index| self.acts().get(index).copied());
                return act.map_or(Vec::new(), |act| self.act(act));
            }
            "add" => {
                let nick = self.places.first().map_or("", |place| &place.network.nick);
                self.page = Page::Setup(Box::new(Form::new(nick)));
            }
            "connect" => return self.connect(self.at.place),
            "disconnect" => return self.disconnect(self.at.place, ""),
            "rejoin" => {
                let name = self.room().map(|room| room.name.clone()).unwrap_or_default();
                let key = self.place().and_then(|it| it.keys.get(&it.traits.fold(&name)).cloned());
                return self.join(self.at.place, &name, &key.unwrap_or_default());
            }
            "list" => return self.list_channels(),
            "agent" => self.switch_agent(),
            "agent_yes" => self.let_agent_in(true),
            "agent_no" => self.let_agent_in(false),
            "catch_up" => return self.catch_up(),
            _ => {
                return match self.page {
                    Page::Setup(_) => self.use_setup(msg),
                    Page::Find => self.use_channels(msg),
                    Page::Talk => Vec::new(),
                };
            }
        }
        Vec::new()
    }

    /// Whether only the person at this computer may do this.
    fn is_for_owner(&self, msg: &Message) -> bool {
        let is_setup = matches!(self.page, Page::Setup(_)) && msg.msg_type != "pick";
        is_setup || msg.msg_type == "add" || msg.msg_type.starts_with("agent")
    }

    /// Something happened in the line where the person writes.
    fn write(&mut self, msg: &Message) -> Vec<Command> {
        if let Some(key) = msg.text("key") {
            self.press(key);
            return Vec::new();
        }
        let text = msg.text("value").unwrap_or_default();
        if msg.payload["submit"] == true {
            return self.submit(text);
        }
        if let Some(room) = self.room_mut() {
            room.draft = text.into();
        }
        Vec::new()
    }

    /// A click on a name begins an answer to that person, and one on an address opens it.
    fn use_log(&mut self, msg: &Message) -> Vec<Command> {
        if let Some(address) = msg.text("link") {
            let go = json!({ "msg_type": "go", "payload": { "value": address } });
            return vec![send_to(
                DESKTOP_ID,
                "os.open",
                json!({ "app": BROWSER_ID, "message": go }),
            )];
        }
        if let (Some(who), Some(room)) = (msg.text("who"), self.room_mut()) {
            room.draft = match room.draft.is_empty() {
                true => format!("{who}: "),
                false => format!("{}{who} ", room.draft),
            };
        }
        Vec::new()
    }

    fn talk_in_private(&mut self) {
        if let Some(nick) = self.picked.take() {
            let spot = self.open(self.at.place, &nick);
            self.go(spot);
        }
    }

    fn act(&mut self, act: Act) -> Vec<Command> {
        let at = self.at.place;
        match act {
            Act::Channels => return self.list_channels(),
            Act::Leave => return self.leave(self.at),
            Act::Comings => self.hides_comings = !self.hides_comings,
            Act::People => self.hides_people = !self.hides_people,
            Act::Settings => {
                if let Some(place) = self.place() {
                    self.page = Page::Setup(Box::new(Form::of(place)));
                }
            }
            Act::Connect => return self.connect(at),
            Act::Disconnect => return self.disconnect(at, ""),
            Act::Orders => return self.submit("/help"),
            Act::Nothing => {}
        }
        Vec::new()
    }
}
