//! The line where the person writes: it finishes names with Tab, and brings back what was sent with
//! Up and Down.

use os_core::ui::ChatKind;
use os_core::{Command, Message};
use serde_json::json;

use super::model::Model;
use super::order_list::ORDERS;
use crate::apps::BROWSER_ID;
use crate::apps::widgets::send_to;
use crate::desktop::DESKTOP_ID;

const MAX_SENT: usize = 100;

#[derive(Default)]
pub struct Typing {
    /// What the person sent, oldest first.
    sent: Vec<String>,
    /// Which of these is in the line now.
    recalled: Option<usize>,
    /// The words that Tab can put there, one after the other.
    options: Vec<String>,
    /// The text before the word, and the whole line after the last Tab.
    before: String,
    finished: String,
    at: usize,
}

impl Typing {
    /// The person is somewhere else now.
    pub fn forget(&mut self) {
        self.recalled = None;
        self.options.clear();
        self.finished.clear();
    }

    pub fn keep(&mut self, text: &str) {
        self.forget();
        if self.sent.last().is_some_and(|last| last == text) {
            return;
        }
        self.sent.push(text.into());
        if self.sent.len() > MAX_SENT {
            self.sent.remove(0);
        }
    }

    /// `None` when there is nothing older.
    fn older(&mut self) -> Option<String> {
        let at = self.recalled.unwrap_or(self.sent.len()).checked_sub(1)?;
        self.recalled = Some(at);
        self.sent.get(at).cloned()
    }

    fn newer(&mut self) -> Option<String> {
        let at = self.recalled? + 1;
        self.recalled = (at < self.sent.len()).then_some(at);
        Some(self.sent.get(at).cloned().unwrap_or_default())
    }

    fn next(&mut self) -> Option<String> {
        let option = self.options.get(self.at)?;
        self.finished = format!("{}{option}", self.before);
        self.at = (self.at + 1) % self.options.len();
        Some(self.finished.clone())
    }
}

impl Model {
    /// Something happened in the line where the person writes.
    pub fn write(&mut self, msg: &Message) -> Vec<Command> {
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
    pub fn use_log(&mut self, msg: &Message) -> Vec<Command> {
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

    /// A key in the line that is not a letter.
    pub fn press(&mut self, key: &str) {
        let line = match key {
            "up" => self.typing.older(),
            "down" => self.typing.newer(),
            "tab" => self.finish_word(),
            _ => None,
        };
        if let (Some(line), Some(room)) = (line, self.room_mut()) {
            room.draft = line;
        }
    }

    /// Another Tab takes the next name that fits.
    fn finish_word(&mut self) -> Option<String> {
        let draft = self.room()?.draft.clone();
        if draft != self.typing.finished || self.typing.options.is_empty() {
            let start = draft.rfind(' ').map_or(0, |at| at + 1);
            let (before, word) = draft.split_at(start);
            self.typing.options = self.words_like(before, word);
            self.typing.before = before.into();
            self.typing.at = 0;
        }
        self.typing.next()
    }

    fn words_like(&self, before: &str, word: &str) -> Vec<String> {
        let Some((place, room)) = self.place().zip(self.room()) else { return Vec::new() };
        if word.is_empty() {
            return Vec::new();
        }
        if before.is_empty()
            && let Some(order) = word.strip_prefix('/')
        {
            let names = ORDERS.iter().map(|order| order.name);
            return names
                .filter(|name| name.starts_with(order))
                .map(|name| format!("/{name} "))
                .collect();
        }
        let traits = &place.traits;
        let wanted = traits.fold(word.trim_start_matches('@'));
        let fits = |name: &str| traits.fold(name).starts_with(&wanted);
        if traits.is_channel(word) {
            let names = place.rooms.iter().map(|room| &room.name);
            return names.filter(|name| fits(name)).map(|name| format!("{name} ")).collect();
        }
        let end = if before.is_empty() { ": " } else { " " };
        // Whoever spoke last is most probably meant.
        let said = |kind| matches!(kind, ChatKind::Said | ChatKind::Did);
        let spoke = room.lines.iter().rev().map(|line| &line.shown);
        let spoke = spoke.filter(|line| said(line.kind) && !line.own).map(|line| line.who.as_str());
        let mut names: Vec<&str> = Vec::new();
        for name in spoke.chain(room.people.iter().map(|person| person.nick.as_str())) {
            let is_there = room.people.is_empty()
                || room.people.iter().any(|person| traits.is_same(&person.nick, name));
            if is_there
                && fits(name)
                && !names.contains(&name)
                && !traits.is_same(name, &place.nick)
            {
                names.push(name);
            }
        }
        names.into_iter().map(|name| format!("{name}{end}")).collect()
    }
}
