//! What the engine says: answers to what the window asked, and news that nobody asked for.

use os_core::mail::{Draft, Letter, MailAnswer, MailChange, MailNews, Reply};
use os_core::{Command, MailAction, tr, tr_with};
use serde::Deserialize;
use serde_json::Value;

use super::invite::{moments, reply_in_words};
use super::list::learn_times;
use super::model::{Model, Notice, Offer, Page, mail};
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
                let is_first = !std::mem::replace(&mut self.is_ready, true);
                let was_empty = self.accounts.is_empty();
                let is_old = action == MailAction::Accounts && self.accounts_asked.end();
                (self.accounts, self.not_sent) = (accounts, not_sent);
                if self.accounts.is_empty() {
                    // Without an account there is nothing else to show.
                    let is_shown = matches!(self.page, Page::Setup(_));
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
            (_, MailAnswer::Found { account, provider, key_page, is_sure }) => {
                if let Page::Setup(form) = &mut self.page {
                    form.take_found(account, provider, key_page, is_sure);
                }
                Vec::new()
            }
            (_, MailAnswer::Rows { query, first, total, rows }) => {
                let is_old = self.list.asked.end();
                if query == self.query {
                    learn_times(&mut self.times, &rows);
                    let list = &mut self.list;
                    (list.first, list.total, list.rows) = (first, total, rows);
                    (list.is_known, list.wanted) = (true, list.wanted.filter(|_| is_old));
                }
                if is_old || query != self.query { self.load_list() } else { Vec::new() }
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
                let text = match is_soon {
                    true => tr("Sending…").into(),
                    false => tr_with("It leaves: {time}", &[("time", &self.times.long(at_ms))]),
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
        self.times.learn(letters.iter().map(|letter| letter.at_ms).chain(invites));
        let before = open.letters.last().map(|letter| letter.id).filter(|it| *it != last);
        let before = before.map(|it| (it, !open.turned.contains(&it)));
        let new = letters.iter().filter(|it| it.unread && !open.seen.contains(&it.id));
        let new: Vec<i64> = new.map(|letter| letter.id).collect();
        let is_read =
            !open.by_other && !open.stays_new && !self.from_os.is_minimized && !new.is_empty();
        if is_read {
            // What was new stays open, also after it counts as read.
            open.turned.extend(new.iter().filter(|it| **it != last));
            open.seen.extend(new);
            letters.iter_mut().for_each(|letter| letter.unread = false);
        }
        // The last one doesn't fold because another one comes after it.
        if let Some((letter, is_shown)) = before {
            let is_unread = letters.iter().any(|it| it.id == letter && it.unread);
            match is_unread == is_shown {
                true => open.turned.remove(&letter),
                false => open.turned.insert(letter),
            };
        }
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
                let writing = Writing { is_untouched, ..Writing::kept(draft) };
                match self.words_for(&action) {
                    Some(words) => self.write_words(writing, words),
                    None => self.write(writing),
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
