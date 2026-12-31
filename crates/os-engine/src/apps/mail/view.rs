//! The window: the tools above, the folders at the left, and beside them the list, a letter, or a page.

use os_core::mail::{MailPlace, MailState};
use os_core::{ButtonKind, Command, IconName, Message, TextStyle, Tone, UiNode, tr, tr_with};
use serde_json::json;

use super::model::{Model, Page, TimeFor};
use crate::apps::SETTINGS_ID;
use crate::apps::settings::PRIVACY;
use crate::apps::widgets::{
    button, column, dim, input, open_app, page, row, scroll, spaced, split, text, with_takes,
};

/// What the menu for the whole window can do.
#[derive(Clone, Copy, PartialEq)]
enum Act {
    Refresh,
    Folders,
    Accounts,
    Hints,
    Keys,
    Line,
}

impl Model {
    pub fn view(&self) -> UiNode {
        if self.part.is_some() {
            let part = page(tr("Mail"), 480, 480, vec![self.view_part()]);
            return with_takes(part, self.takes());
        }
        let content = match (&self.page, self.accounts.is_empty()) {
            _ if !self.is_ready => dim(""),
            (Page::Setup(form), true) => self.view_setup(form),
            (page, _) => split(0.2, self.view_folders(), self.view_page(page)),
        };
        let has_tools = self.is_ready && !self.accounts.is_empty();
        let mut parts = Vec::new();
        if has_tools {
            parts.push(self.tools());
        }
        parts.push(content);
        parts.extend(self.view_time_question().or_else(|| self.view_notice()));
        if has_tools {
            parts.push(dim(self.status()));
        }
        with_takes(self.with_row_menu(page(tr("Mail"), 1100, 700, parts)), self.takes())
    }

    fn view_page(&self, page: &Page) -> UiNode {
        match page {
            Page::Letters => match &self.open {
                Some(open) => split(0.42, self.view_list(), self.view_reader(open)),
                None => self.view_list(),
            },
            // Whoever answers wants to see what they answer.
            Page::Write(writing) => match &self.open {
                Some(open) if writing.answers(open) => {
                    split(0.45, self.view_reader(open), self.view_editor(writing))
                }
                _ => split(0.38, self.view_list(), self.view_editor(writing)),
            },
            Page::Setup(form) => self.view_setup(form),
            Page::Accounts(accounts) => self.view_accounts(accounts),
            Page::Keys => view_keys(),
        }
    }

    fn tools(&self) -> UiNode {
        let write = UiNode::Button {
            id: "write".into(),
            label: tr("Write").into(),
            kind: ButtonKind::Primary,
            disabled: false,
            icon: Some(IconName::Pencil),
            tip: tr("Write a letter (C)").into(),
            active: false,
            tone: Tone::Neutral,
        };
        let search_id = format!("search:{}", self.search_number);
        let mut parts =
            vec![write, input(&search_id, &self.query.words, tr("Search in all letters"))];
        if !self.query.words.is_empty() {
            let is_kept = self.kept.searches.contains(&self.query.words);
            let (id, icon, tip) = if is_kept {
                ("drop_search", IconName::Trash, tr("Take this search out of the list"))
            } else {
                ("keep_search", IconName::Save, tr("Keep this search at the left"))
            };
            parts.push(UiNode::icon_button(id, icon, tip, true));
            parts.push(UiNode::icon_button(
                "search_end",
                IconName::Close,
                tr("End the search"),
                true,
            ));
        }
        if matches!(self.page, Page::Letters) && !self.targets().is_empty() {
            parts.extend(self.tools_for_letters());
        }
        let acts = self.acts();
        parts.push(UiNode::Menu {
            id: "menu".into(),
            label: "…".into(),
            items: acts.iter().map(|act| self.act_in_words(*act).to_string()).collect(),
            icons: Vec::new(),
        });
        row(parts)
    }

    fn acts(&self) -> Vec<Act> {
        let has_folders =
            self.accounts.iter().flat_map(|it| &it.folders).any(|folder| folder.role.is_none());
        let mut acts = vec![Act::Refresh];
        acts.extend(has_folders.then_some(Act::Folders));
        acts.extend([Act::Line, Act::Accounts, Act::Hints, Act::Keys]);
        acts
    }

    fn act_in_words(&self, act: Act) -> &'static str {
        match act {
            Act::Refresh => tr("Look for new mail now"),
            Act::Folders if self.kept.shows_folders => tr("Hide the folders of the server"),
            Act::Folders => tr("Show the folders of the server"),
            Act::Accounts => tr("Accounts"),
            Act::Hints if self.has_hints => tr("Stop suggestions for new mail"),
            Act::Hints => tr("Suggest the next step for new mail"),
            Act::Keys => tr("Show all keys"),
            Act::Line => "-",
        }
    }

    pub fn use_menu(&mut self, msg: &Message) -> Vec<Command> {
        let act = msg.index("index").and_then(|index| self.acts().get(index).copied());
        match act {
            Some(Act::Refresh) => return vec![super::model::mail(os_core::MailAction::Refresh)],
            Some(Act::Folders) => self.kept.shows_folders = !self.kept.shows_folders,
            Some(Act::Accounts) => return self.show_accounts(),
            // The page says what it means before anything is switched on.
            Some(Act::Hints) => {
                return vec![open_app(SETTINGS_ID, "tab", json!({ "index": PRIVACY }), false)];
            }
            Some(Act::Keys) => return self.leave_for(Page::Keys),
            Some(Act::Line) | None => {}
        }
        Vec::new()
    }

    pub fn view_notice(&self) -> Option<UiNode> {
        let notice = self.notice.as_ref()?;
        let style = if notice.is_error { TextStyle::Error } else { TextStyle::Normal };
        let mut parts = vec![text(notice.text.clone(), style)];
        if let Some(offer) = &notice.offer {
            parts.push(button("undo", offer.in_words(), true));
        }
        parts.push(UiNode::icon_button("dismiss", IconName::Close, tr("Close"), true));
        Some(row(parts))
    }

    pub fn view_time_question(&self) -> Option<UiNode> {
        let label = match self.asks_time? {
            TimeFor::Answer => return Some(self.view_day_question()),
            TimeFor::Snooze => tr("Snooze"),
            TimeFor::Send => tr("Send"),
        };
        let is_fine = self.times.typed(&self.typed_time).is_some();
        let example = self.times.example();
        Some(row(vec![
            dim(tr("When?")),
            input("typed_time", &self.typed_time, &example),
            button("typed_time:set", label, is_fine),
            button("no_time", tr("Cancel"), true),
        ]))
    }

    /// The last line: how the accounts are doing.
    fn status(&self) -> String {
        let count = match (self.marked.len(), self.list.total) {
            (0, _) if !self.list.is_known => String::new(),
            (0, 1) if self.has_drafts() => tr("1 letter").into(),
            (0, total) if self.has_drafts() => tr_with("{count} letters", &[("count", &total)]),
            (0, 1) => tr("1 conversation").into(),
            (0, total) => tr_with("{count} conversations", &[("count", &total)]),
            (1, _) => tr("1 chosen").into(),
            (marked, _) => tr_with("{count} chosen", &[("count", &marked)]),
        };
        let states = self.accounts.iter().filter_map(|it| {
            let state = state_in_words(&it.state)?;
            Some(match self.accounts.len() {
                1 => state,
                _ => format!("{}: {state}", it.account.address),
            })
        });
        let parts: Vec<String> =
            [count].into_iter().chain(states).filter(|it| !it.is_empty()).collect();
        parts.join(" · ")
    }

    /// Goes to a page. What the person writes is kept.
    pub fn leave_for(&mut self, page: Page) -> Vec<Command> {
        let commands = self.put_away();
        (self.page, self.begins) = (page, None);
        commands
    }
}

/// Nothing when all is well.
pub fn state_in_words(state: &MailState) -> Option<String> {
    Some(match state {
        MailState::Ready => return None,
        MailState::Connecting => tr("connecting…").into(),
        MailState::Loading { total: 0, .. } => tr("getting your mail…").into(),
        MailState::Loading { done, total } => {
            tr_with("getting your mail, {done} of {total}…", &[("done", done), ("total", total)])
        }
        MailState::Offline { problem } => {
            tr_with("no connection, it tries again soon ({problem})", &[("problem", problem)])
        }
        MailState::Refused { problem } => {
            tr_with("the sign-in doesn't work anymore ({problem})", &[("problem", problem)])
        }
    })
}

/// Every place in words.
pub fn place_in_words(place: MailPlace) -> &'static str {
    match place {
        MailPlace::Inbox => tr("Inbox"),
        MailPlace::Starred => tr("Starred"),
        MailPlace::Snoozed => tr("Snoozed"),
        MailPlace::Drafts => tr("Drafts"),
        MailPlace::Outbox => tr("Outbox"),
        MailPlace::Sent => tr("place|Sent"),
        MailPlace::Archive => tr("place|Archive"),
        MailPlace::Spam => tr("Spam"),
        MailPlace::Trash => tr("Trash"),
        MailPlace::All => tr("All letters"),
        MailPlace::Folder(_) => tr("Folder"),
    }
}

fn view_keys() -> UiNode {
    let line = |(keys, what): (&str, &'static str)| vec![keys.to_string(), tr(what).to_string()];
    let table = UiNode::Table {
        id: "keys".into(),
        headers: vec![tr("keyboard|Key").into(), tr("What it does").into()],
        rows: super::keys::KEYS.into_iter().map(line).collect(),
        icons: Vec::new(),
        selected_index: None,
        selected: None,
        drops: Vec::new(),
        gives: Vec::new(),
        tones: Vec::new(),
        tone_column: None,
    };
    let title = text(tr("Keys in the list of letters"), TextStyle::Heading);
    column(vec![
        scroll("keys_page", vec![spaced(10, vec![title, table])]),
        row(vec![UiNode::button("close", tr("Back to the letters"), ButtonKind::Primary)]),
    ])
}
