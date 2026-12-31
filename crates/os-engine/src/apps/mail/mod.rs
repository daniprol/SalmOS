//! Mail: read, search, answer and write letters, from all accounts of the person in one place.
//!
//! The engine behind [`os_core::Mail`] keeps a copy of the mail on this computer and talks to the servers.
//! This app only asks it for what the window shows, so every list and every letter is there at once.
//! Nothing that somebody wrote goes into the history or the event log: the window begins empty at each
//! start and gets everything again.
//!
//! - `model`, `loads`, `times`, `calendar`: what the window knows.
//! - `answers`, `problems`: what comes from the engine.
//! - `folders`, `list`, `changes`, `offers`, `keys`: finding conversations, and putting them in order.
//! - `reader`, `letter`, `invite`, `links`: reading.
//! - `writing`, `saving`, `files`, `sending`, `people`, `editor`: writing.
//! - `waiting`: letters that come back when nobody answers.
//! - `part`: a conversation in the window of another app.
//! - `setup`, `setup_page`, `accounts`: connecting accounts.
//! - `agent`, `guests`: what others than the person see and can do.

mod accounts;
mod agent;
mod agent_messages;
mod answers;
mod calendar;
mod changes;
mod editor;
mod files;
mod folders;
mod giving;
mod guests;
mod invite;
mod keys;
mod letter;
mod links;
mod list;
mod loads;
mod model;
mod offers;
mod part;
mod people;
mod problems;
mod reader;
mod row_menu;
mod saving;
mod sending;
mod setup;
mod setup_page;
mod times;
mod view;
mod waiting;
mod writing;

use os_core::{
    Actor, App, AppState, Capability, Command, Message, MessageFields, OsError, PartNames,
    SystemInfo, UiNode, message_fields, tr,
};
use serde_json::Value;

use super::MAIL_ID;
use super::private_app::{empty_snapshot, only_the_owner};
use model::Model;

/// What Mail tells when a letter comes.
pub const LETTER: &str = "letter";

#[derive(Default)]
pub struct Mail {
    model: Model,
}

impl App for Mail {
    fn id(&self) -> &str {
        MAIL_ID
    }

    fn title(&self) -> &str {
        tr("Mail")
    }

    fn state_json(&self) -> Value {
        self.model.for_agent()
    }

    /// `opened`, `closing`, `news` and `secret_kept` come from the OS. What the widgets send is only for the person, so it isn't here.
    fn available_messages(&self) -> Vec<String> {
        ["opened", "closing", "news", "secret_kept"]
            .iter()
            .chain(&agent_messages::FOR_AGENTS)
            .map(ToString::to_string)
            .collect()
    }

    fn message_fields(&self) -> MessageFields {
        agent_messages::fields_for_agents()
    }

    /// Each sender has a method of its own, as in every private app: see [`super::private_app`].
    fn update(&mut self, msg: Message) -> Vec<Command> {
        match &msg.actor {
            Actor::System => self.model.take_from_os(&msg),
            Actor::Agent(_) => self.model.take_from_agent(&msg),
            _ if msg.msg_type == "closing" => self.model.put_away(),
            Actor::Human => self.model.take_from_person(&msg),
            Actor::Device(_) if !self.model.is_for_owner() => self.model.take_from_person(&msg),
            Actor::Device(_) | Actor::Remote(_) if self.model.is_for_owner() => only_the_owner(),
            Actor::Device(_) | Actor::Remote(_) => self.model.take_from_guest(&msg),
        }
    }

    fn view(&self) -> UiNode {
        self.model.view()
    }

    /// Without the letter that the person writes to somebody else than the agent, and without pictures.
    fn view_for_agent(&self) -> UiNode {
        self.model.view_for_agent()
    }

    /// The code of an agent would see every letter, and could show buttons that lie.
    fn apply_lua_patch(&mut self, _lua_code: &str) -> Result<(), OsError> {
        Err(OsError::Denied("Mail has private letters in it, so no code can change it".into()))
    }

    fn snapshot(&self) -> AppState {
        empty_snapshot()
    }

    fn restore(&mut self, state: &AppState) -> Result<(), OsError> {
        self.model.restore(&state.model);
        Ok(())
    }

    fn parts(&self) -> PartNames {
        PartNames::from([("letters".into(), "a search in Mail, or \"\" for the inbox".into())])
    }

    /// The engine tells it, see `hear_news` there, so that it also works without a window.
    fn tells(&self) -> MessageFields {
        message_fields(&[(
            LETTER,
            &[("from", "the address of the sender"), ("thread", "the number of the conversation")],
        )])
    }

    /// The message `part` follows, with what to show.
    fn view_as(&mut self, _name: &str) -> Result<(), OsError> {
        Ok(())
    }

    /// `Desktop` is for the browser, the viewer, and the password of an account that goes away.
    fn capabilities(&self) -> Vec<Capability> {
        vec![Capability::Mail, Capability::Desktop, Capability::AskAgent, Capability::FsRead]
    }

    fn is_private(&self) -> bool {
        true
    }

    fn keeps(&self) -> Value {
        self.model.keeps()
    }

    fn is_saving(&self) -> bool {
        self.model.is_saving()
    }

    fn remembers(&self) -> Vec<String> {
        vec!["searches".into(), "shows_folders".into()]
    }

    fn news(&self) -> usize {
        self.model.unread()
    }

    fn observe(&mut self, system: &SystemInfo) {
        let title = tr("Mail");
        let model = &mut self.model;
        model.from_os.observe(system, title);
        model.has_hints = system.settings.mail_hints;
        if let Some(event) = system.events.last() {
            model.times.set_now(event.at_ms);
        }
    }
}

impl Model {
    /// Only the OS brings letters. Anybody else could put words into the mouth of people.
    fn take_from_os(&mut self, msg: &Message) -> Vec<Command> {
        if let Some(at_ms) = msg.payload["at_ms"].as_u64() {
            self.times.set_now(at_ms);
        }
        match msg.msg_type.as_str() {
            "opened" => [self.load_accounts(), self.load_list()].concat(),
            "part" => self.show_part(msg.text("show").unwrap_or_default()),
            "news" => self.take_news(&msg.payload),
            "secret_kept" if msg.payload["is_there"] == true => {
                self.take_password(msg.text("name").unwrap_or_default())
            }
            "mail_answered" => self.take_answer(&msg.payload),
            "files_found" => {
                self.show_found_files(&msg.payload);
                Vec::new()
            }
            "effect_failed" => {
                if msg.text("cmd") == Some("mail") {
                    self.opens_file = None;
                }
                Vec::new()
            }
            _ => Vec::new(),
        }
    }

    fn take_from_person(&mut self, msg: &Message) -> Vec<Command> {
        match msg.msg_type.as_str() {
            "place" => return self.pick_place(msg),
            "search" => return self.search(msg),
            "search_end" => return self.end_search(),
            "keep_search" => return self.keep_search(),
            "drop_search" => return self.drop_search(),
            "letters" => return self.use_list(msg),
            "row" => return self.use_row_menu(msg),
            "write" => return self.write_new(""),
            "refresh" => return vec![model::mail(os_core::MailAction::Refresh)],
            "menu" => return self.use_menu(msg),
            "undo" => return self.take_offer(),
            "part_open" => return self.open_whole(),
            "dismiss" => self.notice = None,
            "typed_time" => return self.type_time(msg),
            "typed_day" => return self.type_day(msg),
            "no_time" => self.asks_time = None,
            _ => {}
        }
        if let Some(commands) = self.change_letters(msg) {
            return commands;
        }
        if let Some(commands) = self.use_reader(msg) {
            return commands;
        }
        match &self.page {
            model::Page::Write(_) => self.use_editor(msg),
            model::Page::Setup(_) => self.use_setup(msg),
            model::Page::Accounts(_) => self.use_accounts(msg),
            _ => Vec::new(),
        }
    }

    /// Whether only the person at this computer may do anything now: a guest must not change who the
    /// person is.
    fn is_for_owner(&self) -> bool {
        matches!(self.page, model::Page::Setup(_) | model::Page::Accounts(_))
    }
}
