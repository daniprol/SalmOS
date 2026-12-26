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
    unread: usize,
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
                icon,
                unread: match place {
                    MailPlace::Inbox => unread(FolderRole::Inbox),
                    MailPlace::Spam => unread(FolderRole::Spam),
                    _ => 0,
                },
            })
            .collect();
        entries.extend(self.kept.searches.iter().map(|words| Entry {
            query: MailQuery { words: words.clone(), ..MailQuery::default() },
            name: words.clone(),
            icon: IconName::Search,
            unread: 0,
        }));
        for it in &self.accounts {
            let account = Some(it.account.id.clone());
            if self.accounts.len() > 1 {
                let inbox = it.folders.iter().find(|it| it.role == Some(FolderRole::Inbox));
                entries.push(Entry {
                    query: MailQuery { account: account.clone(), ..MailQuery::default() },
                    name: it.account.address.clone(),
                    icon: IconName::Mail,
                    unread: inbox.map_or(0, |inbox| inbox.unread),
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
                unread: folder.unread,
            }));
        }
        entries
    }

    pub fn view_folders(&self) -> UiNode {
        let entries = self.entries();
        let is_shown = matches!(self.page, Page::Letters | Page::Write(_));
        let note = |entry: &Entry| match entry.unread {
            0 => String::new(),
            unread => unread.to_string(),
        };
        UiNode::List {
            id: "place".into(),
            icons: entries.iter().map(|entry| entry.icon).collect(),
            notes: entries.iter().map(note).collect(),
            selected_index: entries
                .iter()
                .position(|it| it.query == self.query)
                .filter(|_| is_shown),
            items: entries.into_iter().map(|entry| entry.name).collect(),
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

    pub fn keep_search(&mut self) {
        let words = self.query.words.trim().to_string();
        if !words.is_empty() && !self.kept.searches.contains(&words) {
            self.kept.searches.push(words.clone());
            self.query = MailQuery { words, ..MailQuery::default() };
        }
    }

    pub fn drop_search(&mut self) -> Vec<Command> {
        self.kept.searches.retain(|words| *words != self.query.words);
        self.end_search()
    }
}
