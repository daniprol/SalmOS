//! What the person decides about people: their own card, whom they know, groups, and what they write. These
//! are the `os.` messages that are listed in [`crate::desktop`].

use os_core::{
    AnswerRule, Card, Contact, Group, Lookup, Message, OsError, PeerMessage, Talk, tr, tr_with,
};
use serde_json::Value;

use super::post::{MAX_ABOUT, MAX_NAME, PeopleNews, or_crash};
use super::{MAX_TEXT, limited};
use crate::desktop::text;
use crate::drawer::slug;
use crate::jobs::JobResult;
use crate::runtime::Runtime;

/// The shortest and the longest handle.
const HANDLE: std::ops::RangeInclusive<usize> = 2..=30;
const MAX_CONTACTS: usize = 200;

impl Runtime {
    /// Carries out the messages about people. Only the person sends them.
    pub(crate) fn decide_about_people(&mut self, message: &Message) -> Result<(), OsError> {
        let words = || {
            let words = limited(text(message, "value")?, MAX_TEXT);
            let missing = OsError::Invalid("the message needs `value`".into());
            if words.is_empty() { Err(missing) } else { Ok(words) }
        };
        match message.msg_type.as_str() {
            "os.introduce" => self.introduce(message),
            "os.delete_card" => self.delete_card(),
            "os.find_person" => self.find_person(message),
            "os.github" => self.use_github(message),
            "os.add_person" => self.add_person(text(message, "person")?),
            "os.refuse_person" => {
                let key = text(message, "person")?;
                self.circle.waiting.retain(|it| it.key != key);
                self.circle.accounts.remove(key);
                self.save_people();
                Ok(())
            }
            "os.change_person" => self.change_person(message),
            "os.remove_person" => self.remove_person(text(message, "person")?),
            "os.read_person" => {
                let key = text(message, "person")?;
                self.read_person(key);
                self.check_account(key);
                Ok(())
            }
            "os.say" => {
                let text = words()?;
                self.tell_person(self::text(message, "person")?, PeerMessage::Say { text })
            }
            "os.ask_person" => {
                let question = words()?;
                let people = self.people_named(&[text(message, "person")?.to_string()])?;
                let asked = people.iter().map(|it| self.ask_contact(it, &question, None));
                asked.collect::<Result<Vec<_>, _>>().map(drop)
            }
            "os.answer_person" => self.answer_by_hand(text(message, "talk")?, &words()?),
            "os.refuse_answer" => self.refuse_answer(text(message, "talk")?),
            "os.group" => self.make_group(message),
            "os.change_group" => self.change_group(message),
            "os.remove_group" => {
                let handle = text(message, "group")?;
                self.circle.groups.retain(|it| it.handle != handle);
                self.save_people();
                Ok(())
            }
            other => Err(OsError::Invalid(format!("the OS has no message `{other}`"))),
        }
    }

    /// `os.introduce`: puts the person's own card on the server.
    fn introduce(&mut self, message: &Message) -> Result<(), OsError> {
        let handle = as_handle(text(message, "handle")?);
        if !is_handle(&handle) {
            let rule =
                tr("a @name has 2 to 30 small letters, numbers and hyphens, as in ana-maria");
            return Err(OsError::Invalid(rule.into()));
        }
        let name = limited(message.text("name").unwrap_or_default(), MAX_NAME);
        let name = if name.is_empty() { handle.clone() } else { name };
        let about = limited(message.text("about").unwrap_or_default(), MAX_ABOUT);
        let card = Card { handle, name, about, at_ms: (self.clock)(), ..Card::default() };
        let keep = self.way_to_server()?.keep_card.clone();
        self.jobs
            .spawn(move || keep(card), |kept| JobResult::People(PeopleNews::Kept(or_crash(kept))));
        Ok(())
    }

    /// `os.delete_card`: takes the person's own card from the server. Whom they know stays on this computer.
    fn delete_card(&mut self) -> Result<(), OsError> {
        let Some(me) = self.circle.me.clone() else { return Ok(()) };
        let delete = self.way_to_server()?.delete_card.clone();
        self.jobs.spawn(
            move || delete(me.handle),
            |deleted| JobResult::People(PeopleNews::Deleted(or_crash(deleted))),
        );
        Ok(())
    }

    /// Adds somebody who was found or who waits, or asks a contact again who has not said yes.
    fn add_person(&mut self, key: &str) -> Result<(), OsError> {
        if let Some(contact) = self.circle.contact(key).cloned() {
            return self.say_hello(&contact, false);
        }
        let waits = self.circle.waiting.iter().find(|it| it.key == key).cloned();
        let agreed = waits.is_some();
        let found = self.circle.lookup.people.iter().find(|it| it.card.key == key).cloned();
        let github = found.as_ref().map(|it| it.github.clone());
        let card = waits.or(found.map(|it| it.card));
        let card = card.ok_or_else(|| OsError::Invalid("nobody has this key".into()))?;
        if !self.circle.named(&card.handle).is_empty() || self.circle.group(&card.handle).is_some()
        {
            return Err(OsError::Invalid(tr_with(
                "you already have another @{name}. Remove that one first",
                &[("name", &card.handle)],
            )));
        }
        if self.circle.contacts.len() >= MAX_CONTACTS {
            return Err(OsError::Invalid(tr("there are too many people").into()));
        }
        let contact = Contact { card, agreed, ..Contact::default() };
        self.say_hello(&contact, agreed)?;
        self.circle.waiting.retain(|it| it.key != key);
        self.circle.lookup = Lookup::default();
        self.circle.contacts.push(contact);
        self.save_people();
        if let Some(github) = github {
            self.set_account(key, github);
        }
        Ok(())
    }

    /// `os.change_person`: what the person's agent may tell this contact.
    fn change_person(&mut self, message: &Message) -> Result<(), OsError> {
        let folders = self.folders_in(message)?;
        let answers = match message.payload.get("answers") {
            Some(rule) => Some(serde_json::from_value::<AnswerRule>(rule.clone())?),
            None => None,
        };
        let key = self.contact(text(message, "person")?)?.card.key;
        if let Some(contact) = self.circle.contacts.iter_mut().find(|it| it.card.key == key) {
            contact.answers = answers.unwrap_or(contact.answers);
            contact.folders = folders.unwrap_or_else(|| std::mem::take(&mut contact.folders));
        }
        self.save_people();
        Ok(())
    }

    fn remove_person(&mut self, key: &str) -> Result<(), OsError> {
        let is_theirs = |it: &&Talk| it.with == key;
        let talks: Vec<String> =
            self.circle.talks.iter().filter(is_theirs).map(|it| it.id.clone()).collect();
        talks.iter().for_each(|talk| self.stop_answering(talk));
        self.circle.talks.retain(|it| it.with != key);
        self.circle.contacts.retain(|it| it.card.key != key);
        self.circle.accounts.remove(key);
        self.circle.groups.iter_mut().for_each(|it| it.people.retain(|person| person != key));
        self.save_people();
        Ok(())
    }

    /// `os.group`. The handle comes from the name.
    fn make_group(&mut self, message: &Message) -> Result<(), OsError> {
        let name = limited(text(message, "name")?, MAX_NAME);
        let handle = group_handle(&name);
        if name.is_empty() || !is_handle(&handle) {
            return Err(OsError::Invalid(tr("the group needs a name").into()));
        }
        if !self.circle.named(&handle).is_empty() || self.circle.group(&handle).is_some() {
            return Err(OsError::Invalid(tr_with(
                "you already have another @{name}. Remove that one first",
                &[("name", &handle)],
            )));
        }
        self.circle.groups.push(Group { handle: handle.clone(), name, ..Group::default() });
        let changed = self.fill_group(&handle, message);
        if changed.is_err() {
            self.circle.groups.pop();
        }
        changed
    }

    fn change_group(&mut self, message: &Message) -> Result<(), OsError> {
        self.fill_group(text(message, "group")?, message)
    }

    fn fill_group(&mut self, handle: &str, message: &Message) -> Result<(), OsError> {
        let folders = self.folders_in(message)?;
        let people = message.payload.get("people").map(texts);
        let is_contact = |key: &String| self.circle.contact(key).is_some();
        let people = people.map(|it| it.into_iter().filter(is_contact).collect::<Vec<_>>());
        let group = self.circle.groups.iter_mut().find(|it| it.handle == handle);
        let group =
            group.ok_or_else(|| OsError::Invalid(format!("there is no group `{handle}`")))?;
        group.people = people.unwrap_or_else(|| std::mem::take(&mut group.people));
        group.folders = folders.unwrap_or_else(|| std::mem::take(&mut group.folders));
        self.save_people();
        Ok(())
    }

    /// The folders in a message, when it has some. Others may read what is in them, so each has to be there.
    fn folders_in(&self, message: &Message) -> Result<Option<Vec<String>>, OsError> {
        let Some(folders) = message.payload.get("folders") else { return Ok(None) };
        let mut all = Vec::new();
        for folder in texts(folders) {
            let folder = folder.trim_matches('/').to_string();
            self.workspace.folder(&folder)?;
            // The whole workspace would be everything that the person ever writes.
            if folder.is_empty() || folder == "." || self.is_secret(&folder) {
                return Err(OsError::Denied(tr("choose a folder that is not private").into()));
            }
            if !all.contains(&folder) {
                all.push(folder);
            }
        }
        Ok(Some(all))
    }

    /// The person writes the answer themselves.
    fn answer_by_hand(&mut self, talk: &str, text: &str) -> Result<(), OsError> {
        self.give_answer(talk, text, Vec::new())?;
        self.stop_answering(talk);
        Ok(())
    }
}

/// The handle that a group with this name gets: `lisbon-trip` for `Lisbon trip`.
pub(crate) fn group_handle(name: &str) -> String {
    slug(name, *HANDLE.end()).replace('_', "-")
}

/// `ana` for `@Ana`.
fn as_handle(text: &str) -> String {
    text.trim().trim_start_matches('@').to_lowercase()
}

fn is_handle(text: &str) -> bool {
    HANDLE.contains(&text.len())
        && text.starts_with(|it: char| it.is_ascii_lowercase())
        && text.chars().all(|it| it.is_ascii_lowercase() || it.is_ascii_digit() || it == '-')
}

fn texts(value: &Value) -> Vec<String> {
    let texts = value.as_array().into_iter().flatten().filter_map(Value::as_str);
    texts.map(String::from).collect()
}
