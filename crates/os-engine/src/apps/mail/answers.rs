//! What the engine says: answers to what the window asked, and news that nobody asked for.

use os_core::mail::{
    AccountStatus, Draft, Letter, MailAnswer, MailChange, MailNews, MailQuery, MailRow, Reply,
};
use os_core::{Command, MailAction, tr, tr_with};
use serde::Deserialize;
use serde_json::Value;

use super::invite::{moments, reply_in_words};
use super::list::learn_times;
use super::model::{Model, Notice, Offer, Open, Page, mail};
use super::writing::Writing;
use crate::apps::file_kinds::opens_path;
use crate::apps::widgets::browse;
use crate::apps::widgets::send;

/// For so many letters that come at once the small model is asked. After a night without network the
/// others go without.
const MAX_HINTS: usize = 5;

impl Model {
    pub fn take_news(&mut self, payload: &Value) -> Vec<Command> {
        let Ok(news) = MailNews::deserialize(payload) else { return Vec::new() };
        match news {
            MailNews::Accounts => self.load_accounts(),
            MailNews::Changed => [self.load_list(), self.load_open()].concat(),
            MailNews::New { rows, .. } => {
                let wants_hints = self.has_hints && self.from_os.has_brain;
                let new = rows.into_iter().filter(|row| wants_hints && row.hint.is_none());
                let asks =
                    new.take(MAX_HINTS).map(|row| mail(MailAction::AskHint { thread: row.thread }));
                asks.chain(self.load_list()).collect()
            }
            MailNews::Sent { draft } => {
                if self.offers_unsend(draft) {
                    self.notice = Some(Notice::of(tr("letter|Sent")));
                }
                self.load_list()
            }
            MailNews::NotSent { problem, .. } => {
                let text = tr_with(
                    "A letter was not sent: {problem}. It is in Drafts",
                    &[("problem", &problem)],
                );
                self.notice = Some(Notice::error(text));
                self.load_list()
            }
        }
    }

    fn offers_unsend(&self, draft: i64) -> bool {
        let offer = self.notice.as_ref().and_then(|notice| notice.offer.as_ref());
        matches!(offer, Some(Offer::Unsend(it)) if *it == draft)
    }

    pub fn take_answer(&mut self, payload: &Value) -> Vec<Command> {
        let Ok(action) = MailAction::deserialize(&payload["action"]) else { return Vec::new() };
        match MailAnswer::deserialize(&payload["answer"]) {
            Ok(answer) => self.take(action, answer),
            Err(_) => {
                let problem = payload["problem"].as_str().unwrap_or_default().to_string();
                self.take_problem(action, problem)
            }
        }
    }

    fn take(&mut self, action: MailAction, answer: MailAnswer) -> Vec<Command> {
        match (action, answer) {
            (action, MailAnswer::Accounts { accounts, not_sent }) => {
                self.take_accounts(action, accounts, not_sent)
            }
            (_, MailAnswer::Found { account, provider, key_page, is_sure }) => {
                if let Page::Setup(form) = &mut self.page {
                    form.take_found(account, provider, key_page, is_sure);
                }
                Vec::new()
            }
            (_, MailAnswer::Rows { query, first, total, rows }) => {
                self.take_rows(query, first, total, rows)
            }
            (_, MailAnswer::Thread { thread, subject, letters }) => {
                self.take_thread(thread, subject, letters)
            }
            (
                MailAction::Original { pictures, .. },
                MailAnswer::Original { letter, picture, links },
            ) => {
                let original = self.open.as_mut().and_then(|open| open.original.as_mut());
                let is_it = |it: &&mut super::model::Original| {
                    it.letter == letter && it.has_pictures == pictures
                };
                if let Some(original) = original.filter(is_it) {
                    (original.picture, original.links) = (Some(picture), links);
                }
                Vec::new()
            }
            (_, MailAnswer::People { words, people }) => self.take_people(&words, people),
            (action, MailAnswer::Changed { undo, threads }) => {
                match action {
                    MailAction::Change { change, .. } => {
                        self.tell_change(&change, threads.len(), undo);
                    }
                    _ => self.notice = Some(Notice::of(tr("Undone"))),
                }
                self.load_list()
            }
            (action, MailAnswer::Draft { draft }) => self.take_draft(action, draft),
            (_, MailAnswer::Sending { draft, at_ms }) => {
                self.times.learn([at_ms]);
                let is_soon = at_ms <= self.times.now_ms + 60_000;
                let text = if is_soon {
                    tr("Sending…").into()
                } else {
                    tr_with("It leaves: {time}", &[("time", &self.times.long(at_ms))])
                };
                self.notice = Some(Notice::of(text).with(Offer::Unsend(draft)));
                self.load_list()
            }
            (_, MailAnswer::Page { url }) => {
                self.notice = None;
                vec![browse(&url)]
            }
            (MailAction::KeepFile { letter, file }, MailAnswer::Kept { path }) => {
                if self.opens_file.take_if(|it| *it == (letter, file)).is_some() {
                    return vec![send("os.open", opens_path(&path, false))];
                }
                let text = tr_with("Saved as {path}", &[("path", &path)]);
                self.notice = Some(Notice::of(text).with(Offer::ShowFile(path)));
                Vec::new()
            }
            (action, _) => self.take_done(action),
        }
    }

    fn take_accounts(
        &mut self,
        action: MailAction,
        accounts: Vec<AccountStatus>,
        not_sent: usize,
    ) -> Vec<Command> {
        let is_first = !std::mem::replace(&mut self.is_ready, true);
        let was_empty = self.accounts.is_empty();
        let is_old = action == MailAction::Accounts && self.accounts_asked.end();
        (self.accounts, self.not_sent) = (accounts, not_sent);
        if self.accounts.is_empty() {
            // Without an account there is nothing else to show.
            let is_shown = matches!(self.page, Page::Setup(_)) || self.part.is_some();
            return if is_shown { Vec::new() } else { self.show_setup() };
        }
        let mut commands = self.give_account();
        if is_old {
            commands.extend(self.load_accounts());
        }
        if is_first && self.notice.is_none() {
            self.notice = self.not_sent_in_words();
        }
        if let MailAction::AddAccount { account } = action {
            self.page = Page::Letters;
            let text = tr_with("{address} is connected", &[("address", &account.address)]);
            self.notice = Some(Notice::of(text));
        } else if was_empty && matches!(self.page, Page::Setup(_)) {
            self.page = Page::Letters;
        }
        commands.extend(self.load_list());
        commands
    }

    /// A part of the list. An answer to an older question still shows, if it is for the same search.
    fn take_rows(
        &mut self,
        query: MailQuery,
        first: usize,
        total: usize,
        rows: Vec<MailRow>,
    ) -> Vec<Command> {
        let is_old = self.list.asked.end();
        if query == self.query {
            learn_times(&mut self.times, &rows);
            let list = &mut self.list;
            (list.first, list.total, list.rows) = (first, total, rows);
            (list.is_known, list.wanted) = (true, list.wanted.filter(|_| is_old));
        }
        if is_old || query != self.query { self.load_list() } else { self.open_only_one() }
    }

    fn take_done(&mut self, action: MailAction) -> Vec<Command> {
        match action {
            MailAction::SignIn { .. } => self.add_account(),
            MailAction::AnswerInvite { reply, .. } => {
                let answer: Reply = reply;
                let text =
                    tr_with("You answered: {answer}", &[("answer", &reply_in_words(answer))]);
                self.notice = Some(Notice::of(text));
                [self.load_open(), self.load_list()].concat()
            }
            MailAction::Unsubscribe { .. } => {
                self.notice = Some(Notice::of(tr("You are off this mailing list")));
                Vec::new()
            }
            MailAction::DropDraft { .. } | MailAction::AskHint { .. } => self.load_list(),
            _ => Vec::new(),
        }
    }

    fn take_thread(
        &mut self,
        thread: i64,
        subject: String,
        mut letters: Vec<Letter>,
    ) -> Vec<Command> {
        let Some(open) = self.open.as_mut().filter(|open| open.thread == thread) else {
            return Vec::new();
        };
        let is_old = open.asked.end();
        let Some(last) = letters.last().map(|letter| letter.id) else {
            self.open = None;
            return Vec::new();
        };
        let invites = letters.iter().filter_map(|letter| letter.invite.as_ref()).flat_map(moments);
        let returns = letters.iter().filter_map(|it| it.reminder.map(|it| it.at_ms));
        self.times.learn(letters.iter().map(|letter| letter.at_ms).chain(invites).chain(returns));
        // The letter that was last until now, and whether it was open, before anything changes.
        let before = open.letters.last().map(|letter| letter.id).filter(|it| *it != last);
        let before = before.map(|it| (it, !open.turned.contains(&it)));
        let is_seen = !open.by_other && !open.stays_new && !self.from_os.is_minimized;
        let is_read = is_seen && mark_new_as_read(open, &mut letters, last);
        keep_fold_of_previous_last(open, before, &letters);
        (open.subject, open.letters) = (subject, letters);
        let mut commands = Vec::new();
        if is_read {
            commands.push(self.change_of(vec![thread], MailChange::Read(true), Vec::new()));
        }
        if is_old {
            commands.extend(self.load_open());
        }
        if let Some((_, next)) = self.begins.take_if(|(it, _)| *it == thread) {
            commands.extend(self.begin(next));
        }
        commands
    }

    fn take_draft(&mut self, action: MailAction, draft: Draft) -> Vec<Command> {
        self.times.learn(draft.remind_ms);
        match action {
            MailAction::KeepDraft { draft: sent } => self.take_saved(sent, draft),
            MailAction::AttachFile { .. } | MailAction::DetachFile { .. } => {
                if let Some(it) = self.writing().filter(|it| it.draft.id == draft.id) {
                    (it.draft.files, it.doubt) = (draft.files, None);
                }
                Vec::new()
            }
            MailAction::Answer { .. } | MailAction::Forward { .. } => {
                let is_untouched = matches!(action, MailAction::Answer { .. });
                let mut writing = Writing { is_untouched, ..Writing::kept(draft) };
                match self.words_for(&action) {
                    Some(words) => self.write_words(writing, words),
                    None => {
                        self.write_reminder(&mut writing.draft);
                        self.write(writing)
                    }
                }
            }
            MailAction::Unsend { .. } => {
                self.notice = Some(Notice::of(tr("It was not sent")));
                self.write(Writing::kept(draft))
            }
            _ => self.write(Writing::kept(draft)),
        }
    }
}

/// The person sees the new letters of the open conversation, so they count as read. Whether there were any.
fn mark_new_as_read(open: &mut Open, letters: &mut [Letter], last: i64) -> bool {
    let new = letters.iter().filter(|it| it.unread && !open.seen.contains(&it.id));
    let new: Vec<i64> = new.map(|letter| letter.id).collect();
    if new.is_empty() {
        return false;
    }
    // What was new stays open, also after it counts as read.
    open.turned.extend(new.iter().filter(|it| **it != last));
    open.seen.extend(new);
    for letter in letters.iter_mut() {
        letter.unread = false;
    }
    true
}

/// The letter that was last doesn't fold only because another one comes after it now: it stays as open
/// as it was. `before` is that letter, and whether it was open.
fn keep_fold_of_previous_last(open: &mut Open, before: Option<(i64, bool)>, letters: &[Letter]) {
    let Some((letter, is_shown)) = before else { return };
    let is_unread = letters.iter().any(|it| it.id == letter && it.unread);
    if is_unread == is_shown {
        open.turned.remove(&letter);
    } else {
        open.turned.insert(letter);
    }
}
