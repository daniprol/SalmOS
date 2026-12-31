//! The places at the left, and searching.

use os_core::mail::{FolderRole, MailFolder, MailPlace, MailQuery};
use os_core::{Command, IconName, Message, UiNode};

use super::model::{Model, Page};
use super::view::place_in_words;

const PLACES: [(MailPlace, IconName); 9] = [
    (MailPlace::Inbox, IconName::Inbox),
    (MailPlace::Starred, IconName::Star),
    (MailPlace::Snoozed, IconName::Snooze),
    (MailPlace::Drafts, IconName::Pencil),
    (MailPlace::Outbox, IconName::Clock),
    (MailPlace::Sent, IconName::Send),
    (MailPlace::Archive, IconName::Archive),
    (MailPlace::Spam, IconName::Warning),
    (MailPlace::Trash, IconName::Trash),
];

/// A row at the left.
struct Entry {
    query: MailQuery,
    name: String,
    icon: IconName,
    /// Of new letters, or of those that could not be sent.
    count: usize,
}

impl Model {
    fn entries(&self) -> Vec<Entry> {
        let roles = self.accounts.iter().flat_map(|it| &it.folders);
        let unread = |role: FolderRole| {
            roles.clone().filter(|it| it.role == Some(role)).map(|it| it.unread).sum()
        };
        let mut entries: Vec<Entry> = PLACES
            .into_iter()
            .map(|(place, icon)| Entry {
                query: MailQuery { place, ..MailQuery::default() },
                name: place_in_words(place).into(),
                // The rows of these letters have it too.
                icon: match place {
                    MailPlace::Drafts if self.not_sent > 0 => IconName::Warning,
                    _ => icon,
                },
                count: match place {
                    MailPlace::Inbox => unread(FolderRole::Inbox),
                    MailPlace::Spam => unread(FolderRole::Spam),
                    MailPlace::Drafts => self.not_sent,
                    _ => 0,
                },
            })
            .collect();
        entries.extend(self.kept.searches.iter().map(|words| Entry {
            query: MailQuery { words: words.clone(), ..MailQuery::default() },
            name: words.clone(),
            icon: IconName::Search,
            count: 0,
        }));
        for it in &self.accounts {
            let account = Some(it.account.id.clone());
            if self.accounts.len() > 1 {
                let inbox = it.folders.iter().find(|it| it.role == Some(FolderRole::Inbox));
                entries.push(Entry {
                    query: MailQuery { account: account.clone(), ..MailQuery::default() },
                    name: it.account.address.clone(),
                    icon: IconName::Mail,
                    count: inbox.map_or(0, |inbox| inbox.unread),
                });
            }
            let folders =
                it.folders.iter().filter(|it| self.kept.shows_folders && it.role.is_none());
            entries.extend(folders.map(|folder: &MailFolder| Entry {
                query: MailQuery {
                    place: MailPlace::Folder(folder.id),
                    account: account.clone(),
                    ..MailQuery::default()
                },
                name: folder.name.clone(),
                icon: IconName::Folder,
                count: folder.unread,
            }));
        }
        entries
    }

    pub fn view_folders(&self) -> UiNode {
        let entries = self.entries();
        let is_shown = matches!(self.page, Page::Letters | Page::Write(_));
        let note = |entry: &Entry| match entry.count {
            0 => String::new(),
            count => count.to_string(),
        };
        UiNode::List {
            depths: Vec::new(),
            id: "place".into(),
            icons: entries.iter().map(|entry| entry.icon).collect(),
            notes: entries.iter().map(note).collect(),
            selected_index: entries
                .iter()
                .position(|it| it.query == self.query)
                .filter(|_| is_shown),
            selected: None,
            drops: Vec::new(),
            gives: Vec::new(),
            items: entries.into_iter().map(|entry| entry.name).collect(),
            tones: Vec::new(),
        }
    }

    pub fn pick_place(&mut self, msg: &Message) -> Vec<Command> {
        let index = msg.index("index").unwrap_or(usize::MAX);
        let Some(entry) = self.entries().into_iter().nth(index) else { return Vec::new() };
        let commands = self.leave_for(Page::Letters);
        [commands, self.go(entry.query)].concat()
    }

    /// Every letter counts at once, because the search is on this computer.
    pub fn search(&mut self, msg: &Message) -> Vec<Command> {
        let Some(words) = msg.text("value") else { return Vec::new() };
        if words == self.query.words {
            return Vec::new();
        }
        // The place that the person was in comes back at the end.
        let query = MailQuery { words: words.into(), ..self.query.clone() };
        let commands = self.leave_for(Page::Letters);
        [commands, self.go(query)].concat()
    }

    pub fn end_search(&mut self) -> Vec<Command> {
        self.go(MailQuery { words: String::new(), ..self.query.clone() })
    }

    /// From now on it finds letters everywhere, wherever the person was when they typed it.
    pub fn keep_search(&mut self) -> Vec<Command> {
        let words = self.query.words.trim().to_string();
        if words.is_empty() || self.kept.searches.contains(&words) {
            return Vec::new();
        }
        self.kept.searches.push(words.clone());
        let query = MailQuery { words, ..MailQuery::default() };
        if query == self.query { Vec::new() } else { self.go(query) }
    }

    pub fn drop_search(&mut self) -> Vec<Command> {
        self.kept.searches.retain(|words| *words != self.query.words);
        self.end_search()
    }
}
