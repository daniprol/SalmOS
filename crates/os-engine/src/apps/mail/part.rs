//! Mail as a part of another window: the conversations that a search finds, and one of them to read and answer.
//! There is less room than in the window of Mail, so everything is in one column and the rest is one button away.
//! See `desktop/parts.rs`.

use os_core::mail::MailQuery;
use os_core::{ButtonKind, Command, IconName, TextStyle, Tone, UiNode, tr, tr_with};
use serde_json::json;

use super::model::{Model, Page};
use super::view::state_in_words;
use crate::apps::MAIL_ID;
use crate::apps::widgets::{column, dim, open_app, row, spaced, text};

/// What is only there in a part.
pub struct Part {
    /// The first conversations are not here yet. When it is only one, it opens by itself.
    opens_only_one: bool,
}

impl Model {
    /// The OS says what the part shows, the first time or because the app around it wants something else.
    pub fn show_part(&mut self, words: &str) -> Vec<Command> {
        self.part = Some(Part { opens_only_one: true });
        let commands = [self.leave_for(Page::Letters), self.load_accounts()].concat();
        [commands, self.go(MailQuery { words: words.into(), ..MailQuery::default() })].concat()
    }

    /// Nobody has to click on the only conversation that there is. It stays new, because the person has not looked at
    /// it yet.
    pub fn open_only_one(&mut self) -> Vec<Command> {
        let Some(part) = self.part.as_mut().filter(|_| self.list.is_known) else {
            return Vec::new();
        };
        let is_first = std::mem::take(&mut part.opens_only_one);
        let is_free = self.open.is_none() && matches!(self.page, Page::Letters);
        match &self.list.rows[..] {
            [row] if is_first && is_free && self.list.total == 1 => {
                let thread = row.thread;
                self.chosen = Some(thread);
                self.open_thread(thread, true)
            }
            _ => Vec::new(),
        }
    }

    /// The same search in the window of Mail.
    pub fn open_whole(&self) -> Vec<Command> {
        vec![open_app(MAIL_ID, "search", json!({ "value": self.query.words }), true)]
    }

    pub fn view_part(&self) -> UiNode {
        if !self.is_ready {
            return row(vec![dim(""), open_whole_button()]);
        }
        if self.accounts.is_empty() {
            let words = tr("No mail account is connected yet. Open Mail to do that.");
            return row(vec![dim(words), open_whole_button()]);
        }
        let mut parts = Vec::new();
        match (&self.page, &self.open) {
            (Page::Write(writing), Some(open)) if writing.answers(open) => {
                parts.extend([
                    self.view_reader(open),
                    UiNode::Separator,
                    self.view_editor(writing),
                ]);
            }
            (Page::Write(writing), _) => parts.push(self.view_editor(writing)),
            (_, Some(open)) => {
                parts.push(self.view_reader(open));
                parts.push(answer_tools());
            }
            _ => {
                let title = match self.query.words.as_str() {
                    "" => tr("Mail").to_string(),
                    words => tr_with("Mail: {words}", &[("words", &words)]),
                };
                parts.push(row(vec![text(title, TextStyle::Strong), open_whole_button()]));
                parts.push(self.view_list());
            }
        }
        parts.extend(self.view_time_question().or_else(|| self.view_notice()));
        parts.extend(self.accounts.iter().find_map(|it| state_in_words(&it.state)).map(dim));
        column(parts)
    }

    /// What the agent says about the conversation that is open.
    pub fn view_summary(&self, thread: i64) -> Option<UiNode> {
        let (_, words) = self.summary.as_ref().filter(|(of, _)| *of == thread)?;
        let title = dim(tr("In short, from the agent"));
        Some(spaced(2, vec![title, text(words.clone(), TextStyle::Normal), spaced(4, vec![])]))
    }
}

pub fn open_whole_button() -> UiNode {
    UiNode::icon_button("part_open", IconName::Mail, tr("Open in Mail"), true)
}

fn answer_tools() -> UiNode {
    let icon = |id: &str, icon, tip| UiNode::icon_button(id, icon, tip, true);
    row(vec![
        UiNode::Button {
            id: "reply".into(),
            label: tr("Reply").into(),
            kind: ButtonKind::Primary,
            disabled: false,
            icon: Some(IconName::Reply),
            tip: String::new(),
            active: false,
            tone: Tone::Neutral,
        },
        icon("reply_all", IconName::ReplyAll, tr("Reply to all")),
        icon("forward", IconName::Forward, tr("Forward")),
        icon("archive", IconName::Archive, tr("act|Archive")),
    ])
}
