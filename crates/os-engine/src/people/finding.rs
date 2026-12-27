//! Looking for people on the server, by their name, their @name or their account on GitHub.

use os_core::{Lookup, Message, OsError, Person};

use super::limited;
use super::post::{MAX_NAME, PeopleNews, or_crash, tidy};
use crate::apps::PEOPLE_ID;
use crate::desktop::text;
use crate::jobs::JobResult;
use crate::runtime::Runtime;

/// The server wants at least so many letters.
const MIN_LETTERS: usize = 2;
/// While the person types, it waits for the next letter before it asks the server.
const PAUSE_MS: u64 = 300;

impl Runtime {
    /// `os.find_person`. With `typing`, more letters may come.
    pub(super) fn find_person(&mut self, message: &Message) -> Result<(), OsError> {
        self.way_to_server()?;
        let words = as_words(text(message, "value")?);
        if words.chars().filter(|it| !it.is_whitespace()).count() < MIN_LETTERS {
            self.circle.lookup = Lookup { words, is_done: true, ..Lookup::default() };
            self.post.find_ms = None;
            return Ok(());
        }
        let is_typing = message.payload.get("typing").is_some_and(|it| it == true);
        let before = std::mem::take(&mut self.circle.lookup);
        if before.is_done && before.words == words && is_typing {
            self.circle.lookup = before;
            return Ok(());
        }
        self.circle.lookup = Lookup { words, people: before.people, is_done: false };
        self.post.find_ms = Some((self.clock)() + if is_typing { PAUSE_MS } else { 0 });
        self.find_when_due();
        Ok(())
    }

    /// Part of every tick.
    pub(super) fn find_when_due(&mut self) {
        if self.post.find_ms.is_none_or(|due| (self.clock)() < due) {
            return;
        }
        self.post.find_ms = None;
        let Some(find) = self.online.as_ref().map(|online| online.find_people.clone()) else {
            return;
        };
        let words = self.circle.lookup.words.clone();
        let wanted = words.clone();
        self.jobs.spawn(
            move || find(wanted),
            |result| JobResult::People(PeopleNews::Found { words, result: or_crash(result) }),
        );
    }

    pub(super) fn found_people_online(
        &mut self,
        words: String,
        result: Result<Vec<Person>, OsError>,
    ) {
        // The person typed something else in the meantime.
        if self.circle.lookup.words != words {
            return;
        }
        self.version += 1;
        let people = result.unwrap_or_else(|error| {
            self.show_error(PEOPLE_ID, error.to_string());
            Vec::new()
        });
        let me = self.circle.me.as_ref().map(|card| card.key.clone());
        let others = people.into_iter().filter(|it| Some(&it.card.key) != me.as_ref());
        let people = others.map(|it| Person { card: tidy(it.card), ..it }).collect();
        self.circle.lookup = Lookup { words, people, is_done: true };
    }

    /// Asks the server which account on GitHub somebody has, who is a contact or wants to be one.
    pub(super) fn check_account(&mut self, key: &str) {
        let waiting = self.circle.waiting.iter().find(|it| it.key == key);
        let card = self.circle.contact(key).map(|it| &it.card).or(waiting);
        let (Some(card), Some(online)) = (card, &self.online) else { return };
        let (find, handle, key) =
            (online.find_people.clone(), card.handle.clone(), key.to_string());
        self.jobs.spawn(
            move || find(handle),
            |result| JobResult::People(PeopleNews::Checked { key, result: or_crash(result) }),
        );
    }

    /// Nobody waits for this, so an error is no news.
    pub(super) fn checked(&mut self, key: &str, result: Result<Vec<Person>, OsError>) {
        let people = result.unwrap_or_default();
        if let Some(person) = people.into_iter().find(|it| it.card.key == key) {
            self.set_account(key, person.github);
        }
    }

    pub(super) fn set_account(&mut self, key: &str, github: Option<String>) {
        if self.circle.accounts.get(key) == github.as_ref() {
            return;
        }
        match github {
            Some(login) => self.circle.accounts.insert(key.into(), limited(&login, MAX_NAME)),
            None => self.circle.accounts.remove(key),
        };
        self.save_people();
    }
}

/// People paste the address of a profile too.
fn as_words(text: &str) -> String {
    let text = text.trim();
    let text = text.strip_prefix("https://").unwrap_or(text);
    let text = text.strip_prefix("github.com/").unwrap_or(text);
    limited(text.trim_start_matches('@').trim_end_matches('/'), 60)
}
