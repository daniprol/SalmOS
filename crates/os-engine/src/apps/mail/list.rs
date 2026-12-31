//! The list of conversations: what each row says, and what a click or a key on a row does.

use os_core::mail::{HintAction, MailHint, MailPlace, MailRow, Person};
use os_core::ui::FeedRow;
use os_core::{Command, IconName, MailAction, Message, UiNode, tr, tr_with};

use super::giving::letter_as_values;
use super::model::{Model, Next, Notice, Offer, Open, Page, mail};
use super::times::Times;
use crate::apps::widgets::{shorten, spaced, text};

/// The longest list that it asks for at once.
const MAX_ROWS: usize = 500;
/// How many people stand in a row.
const MAX_PEOPLE: usize = 3;

impl Model {
    pub fn view_list(&self) -> UiNode {
        if self.list.is_known && self.list.total == 0 {
            let empty = match self.query.place {
                _ if !self.query.words.trim().is_empty() => tr("Nothing found"),
                MailPlace::Inbox => tr("Nothing is waiting for you"),
                _ => tr("Nothing here"),
            };
            return spaced(8, vec![text(empty, os_core::TextStyle::Dim)]);
        }
        let at = self.list.rows.iter().position(|row| Some(row.thread) == self.chosen);
        UiNode::Feed {
            id: self.list_id(),
            rows: self.list.rows.iter().map(|row| self.view_row(row)).collect(),
            first: self.list.first,
            total: self.list.total,
            selected_index: at.map(|at| at + self.list.first),
        }
    }

    /// Each place remembers how far it is scrolled.
    pub fn list_id(&self) -> String {
        let place = match self.query.place {
            MailPlace::Folder(folder) => folder.to_string(),
            place => format!("{place:?}").to_lowercase(),
        };
        let account = self.query.account.as_deref().unwrap_or_default();
        format!("letters:{place}{}{account}", if account.is_empty() { "" } else { "." })
    }

    fn view_row(&self, row: &MailRow) -> FeedRow {
        let icons = [
            (row.starred, IconName::Star),
            (row.has_files, IconName::Attach),
            (row.answered, IconName::Reply),
            (row.due_ms.is_some(), IconName::Snooze),
            (!row.problem.is_empty(), IconName::Warning),
        ];
        let when = self.times.short(row.due_ms.unwrap_or(row.at_ms));
        let is_to_others = self.has_drafts() || self.query.place == MailPlace::Sent;
        let mut title = self.names(&row.people);
        if is_to_others {
            title = if title.is_empty() {
                tr("Nobody yet").into()
            } else {
                tr_with("To {name}", &[("name", &title)])
            };
        }
        if row.letters > 1 {
            title = format!("{title} ({})", row.letters);
        }
        FeedRow {
            title,
            line: subject(&row.subject),
            start: row.start.clone(),
            note: if row.problem.is_empty() { when } else { tr("Not sent").into() },
            icons: icons.into_iter().filter(|(shows, _)| *shows).map(|(_, icon)| icon).collect(),
            strong: row.unread,
            marked: self.marked.contains(&row.thread),
            hint: row.hint.as_ref().map(hint_in_words).unwrap_or_default(),
            gives: letter_as_values(row, &self.times),
        }
    }

    /// The people of a conversation in a few words: the first names when there are several.
    fn names(&self, people: &[Person]) -> String {
        let mut names: Vec<&str> = Vec::new();
        for person in people {
            let name = name_of(person);
            let name = match people.len() {
                1 => name,
                _ if self.is_own(person) => tr("me"),
                _ => first_name(name),
            };
            if !names.contains(&name) {
                names.push(name);
            }
        }
        // The latest are the last.
        let skipped = names.len().saturating_sub(MAX_PEOPLE);
        let start = if skipped > 0 { "… " } else { "" };
        format!("{start}{}", names[skipped..].join(", "))
    }

    /// Whether it is the person themselves.
    pub fn is_own(&self, person: &Person) -> bool {
        let mut accounts = self.accounts.iter().map(|it| &it.account.address);
        accounts.any(|address| address.eq_ignore_ascii_case(&person.address))
    }

    pub fn use_list(&mut self, msg: &Message) -> Vec<Command> {
        if let Some(key) = msg.text("key") {
            return self.press(key);
        }
        if !self.list.is_known {
            return Vec::new();
        }
        if let (Some(first), Some(count)) = (msg.index("first"), msg.index("count")) {
            self.list.wanted = Some((first, count.min(MAX_ROWS)));
            return self.load_list();
        }
        let index = msg.index("index").and_then(|index| index.checked_sub(self.list.first));
        let Some(row) = index.and_then(|index| self.list.rows.get(index)) else {
            return Vec::new();
        };
        let (thread, hint) = (row.thread, row.hint.clone());
        if msg.payload["mark"] == true {
            if !self.marked.remove(&thread) {
                self.marked.insert(thread);
            }
            return Vec::new();
        }
        // A right click
        if msg.payload["selected"].is_array() {
            self.marked.clear();
            return self.choose(thread);
        }
        if msg.payload["accept"] == true {
            return hint.map_or(Vec::new(), |hint| self.accept(thread, hint));
        }
        self.show(thread)
    }

    /// Opens a row: a conversation to read, or a draft to write on.
    pub fn show(&mut self, thread: i64) -> Vec<Command> {
        let commands = self.leave_for(Page::Letters);
        self.chosen = Some(thread);
        let next = match self.query.place {
            MailPlace::Drafts => vec![mail(MailAction::OpenDraft { draft: thread })],
            // Looking at it must not stop it.
            MailPlace::Outbox => {
                self.explain_outbox(thread);
                Vec::new()
            }
            _ => {
                let opens = self.open_thread(thread, false);
                self.begin_reminder(thread);
                opens
            }
        };
        [commands, next].concat()
    }

    pub fn open_thread(&mut self, thread: i64, by_agent: bool) -> Vec<Command> {
        let by_other = by_agent || self.is_guest;
        self.begins = None;
        match &mut self.open {
            Some(open) if open.thread == thread => {
                open.by_other &= by_other;
                if !by_other {
                    open.stays_new = false;
                    open.seen.clear();
                }
            }
            _ => self.open = Some(Open { thread, by_other, ..Open::default() }),
        }
        self.load_open()
    }

    fn explain_outbox(&mut self, draft: i64) {
        let Some(row) = self.row(draft) else { return };
        let when = self.times.long(row.due_ms.unwrap_or(row.at_ms));
        let name = subject(&row.subject);
        let text = if row.problem.is_empty() {
            tr_with("“{subject}” leaves: {time}", &[("subject", &name), ("time", &when)])
        } else {
            tr_with(
                "“{subject}” was not sent yet, and it tries again: {problem}",
                &[("subject", &name), ("problem", &row.problem)],
            )
        };
        self.notice = Some(Notice::of(text).with(Offer::Unsend(draft)));
    }

    /// The person pressed Tab, or clicked on a suggestion.
    fn accept(&mut self, thread: i64, hint: MailHint) -> Vec<Command> {
        match hint {
            MailHint::Code { code } => {
                self.notice =
                    Some(Notice::of(tr_with("{code} is on the clipboard", &[("code", &code)])));
                vec![Command::Copy { text: code }]
            }
            MailHint::File { letter, file, .. } => self.open_file(letter, file),
            MailHint::Invite { .. } | MailHint::Remind { .. } => self.show(thread),
            MailHint::Suggested { action } => {
                self.marked.clear();
                self.chosen = Some(thread);
                match action {
                    HintAction::Reply => self.begin_row(thread, Next::Reply),
                    HintAction::Archive => self.press("e"),
                    HintAction::Star => self.press("s"),
                    HintAction::Snooze => self.press("h"),
                    // The letter shows which list it is, so the person looks at it first.
                    HintAction::Unsubscribe => self.show(thread),
                }
            }
        }
    }
}

pub fn subject(subject: &str) -> String {
    if subject.trim().is_empty() { tr("(no subject)").into() } else { subject.into() }
}

/// Only what the app itself says, never a text of the letter but a code and the name of a file.
fn hint_in_words(hint: &MailHint) -> String {
    match hint {
        MailHint::Code { code } => tr_with("Copy {code}", &[("code", &shorten(code, 12))]),
        MailHint::File { name, .. } => tr_with("Open {name}", &[("name", &shorten(name, 24))]),
        MailHint::Invite { .. } => tr("Answer the invitation").into(),
        MailHint::Remind { .. } => tr("Write a reminder").into(),
        MailHint::Suggested { action } => match action {
            HintAction::Reply => tr("Reply"),
            HintAction::Archive => tr("act|Archive"),
            HintAction::Star => tr("Add a star"),
            HintAction::Snooze => tr("Tomorrow"),
            HintAction::Unsubscribe => tr("Unsubscribe"),
        }
        .into(),
    }
}

/// Companies often write `Lopez, Ana`. In `Acme, Inc.` nobody is called Inc.
fn first_name(name: &str) -> &str {
    let first = |text: &'_ str| text.split([' ', '@']).next().map(str::len).unwrap_or(text.len());
    let after = name.split_once(", ").map(|(_, after)| after.trim_start());
    let is_kind = |word: &str| word.contains('.') || ["Inc", "LLC", "Ltd", "GmbH"].contains(&word);
    match after.map(|after| &after[..first(after)]) {
        Some(word) if !word.is_empty() && !is_kind(word) => word,
        _ => name[..first(name)].trim_end_matches(','),
    }
}

pub fn name_of(person: &Person) -> &str {
    if person.name.trim().is_empty() { &person.address } else { person.name.trim() }
}

/// All moments that the rows show.
pub fn learn_times(times: &mut Times, rows: &[MailRow]) {
    times.learn(rows.iter().flat_map(|row| [Some(row.at_ms), row.due_ms]).flatten());
}

#[cfg(test)]
mod tests {
    use super::first_name;

    #[test]
    fn a_first_name_can_come_last() {
        for (name, first) in [
            ("Ana Lopez", "Ana"),
            ("Lopez, Ana", "Ana"),
            ("Lopez Vega, Ana María (Office)", "Ana"),
            ("Acme, Inc.", "Acme"),
            ("Boats, GmbH", "Boats"),
            ("Ana,", "Ana"),
            ("ana@home.example", "ana"),
            ("林 小雨", "林"),
        ] {
            assert_eq!(first_name(name), first, "{name}");
        }
    }
}
