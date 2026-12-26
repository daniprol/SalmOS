//! Putting conversations in order: archive, trash, stars and so on, with the way back.

use os_core::mail::{MailChange, MailPlace};
use os_core::{Command, IconName, MailAction, Message, UiNode, fill, tr, tr_with};
use serde_json::json;

use super::model::{Model, Notice, Offer, TimeFor, mail};
use super::times::Later;
use crate::apps::BROWSER_ID;
use crate::apps::file_kinds::opens_path;
use crate::apps::widgets::send;

/// What the menu `…` for conversations can do.
#[derive(Clone, Copy, PartialEq)]
enum More {
    Unread,
    Read,
    Spam,
    Inbox,
    Delete,
    Unsubscribe,
    CopyText,
    Ask,
}

impl Model {
    /// The buttons for what is chosen.
    pub fn tools_for_letters(&self) -> Vec<UiNode> {
        let tool = |id: &str, icon, tip: &str| UiNode::icon_button(id, icon, tip, true);
        if self.has_drafts() {
            let is_draft = self.query.place == MailPlace::Drafts;
            return is_draft
                .then(|| tool("trash", IconName::Trash, tr("Throw away (#)")))
                .into_iter()
                .collect();
        }
        let mut parts = Vec::new();
        if self.marked.is_empty() && self.open.is_some() {
            parts.push(tool("reply", IconName::Reply, tr("Reply (R)")));
            parts.push(tool("reply_all", IconName::ReplyAll, tr("Reply to all (A)")));
            parts.push(tool("forward", IconName::Forward, tr("Forward (F)")));
        }
        if self.query.place != MailPlace::Archive {
            parts.push(tool("archive", IconName::Archive, tr("Archive (E)")));
        }
        if self.query.place != MailPlace::Trash {
            parts.push(tool("trash", IconName::Trash, tr("Move to the trash (#)")));
        }
        let is_starred = self.is_starred();
        let tip = if is_starred { tr("Take the star away (S)") } else { tr("Add a star (S)") };
        let mut star = tool("star", IconName::Star, tip);
        if let UiNode::Button { active, .. } = &mut star {
            *active = is_starred;
        }
        parts.push(star);
        let times = self.times.choices().into_iter().map(|later| self.times.in_words(later));
        let another = ["-", tr("Another time…")].map(String::from);
        parts.push(menu("snooze", tr("Snooze"), times.chain(another).collect()));
        let folders = self.folders_for_move();
        if !folders.is_empty() {
            let names = folders.into_iter().map(|(_, name)| name).collect();
            parts.push(menu("move", tr("Move"), names));
        }
        let more = self.more().into_iter().map(|act| more_in_words(act).into()).collect();
        parts.push(menu("more", tr("More"), more));
        parts
    }

    fn is_starred(&self) -> bool {
        self.targets().iter().any(|thread| self.row(*thread).is_some_and(|row| row.starred))
    }

    fn is_unread(&self) -> bool {
        self.targets().iter().any(|thread| self.row(*thread).is_some_and(|row| row.unread))
    }

    /// The folders of the server that these letters can go to. They must all be from one account.
    fn folders_for_move(&self) -> Vec<(i64, String)> {
        let targets = self.targets();
        let mut accounts = targets.iter().filter_map(|it| self.row(*it)).map(|row| &row.account);
        let Some(account) = accounts.next().filter(|first| accounts.all(|it| it == *first)) else {
            return Vec::new();
        };
        let folders = self.account(account).into_iter().flat_map(|it| &it.folders);
        let own = folders.filter(|it| it.role.is_none());
        own.map(|folder| (folder.id, folder.name.clone())).collect()
    }

    fn more(&self) -> Vec<More> {
        let is_away = matches!(self.query.place, MailPlace::Trash | MailPlace::Spam);
        let is_open = self.marked.is_empty() && self.open.is_some();
        let has_list = self.last_letter().is_some_and(|letter| letter.unsubscribe.is_some());
        let offers = [
            (More::Unread, !self.is_unread()),
            (More::Read, self.is_unread()),
            (More::Inbox, self.query.place != MailPlace::Inbox),
            (More::Spam, self.query.place != MailPlace::Spam),
            (More::Delete, is_away),
            (More::Unsubscribe, is_open && has_list),
            (More::CopyText, is_open),
            (More::Ask, is_open && self.has_brain),
        ];
        offers.into_iter().filter(|(_, fits)| *fits).map(|(act, _)| act).collect()
    }

    /// The messages of these buttons. `None` for all others.
    pub fn change_letters(&mut self, msg: &Message) -> Option<Vec<Command>> {
        let index = msg.index("index");
        Some(match msg.msg_type.as_str() {
            "archive" => self.press("e"),
            "trash" => self.press("#"),
            "star" => self.press("s"),
            "snooze" => match index.and_then(|index| self.times.choices().get(index).copied()) {
                Some(later) => self.snooze(later),
                None => {
                    self.asks_time = Some(TimeFor::Snooze);
                    Vec::new()
                }
            },
            "move" => {
                let folder = index.and_then(|index| self.folders_for_move().get(index).cloned());
                folder.map_or(Vec::new(), |(id, _)| self.change(MailChange::Move(id)))
            }
            "more" => {
                let act = index.and_then(|index| self.more().get(index).copied());
                act.map_or(Vec::new(), |act| self.do_more(act))
            }
            _ => return None,
        })
    }

    fn do_more(&mut self, act: More) -> Vec<Command> {
        match act {
            More::Unread => self.change(MailChange::Read(false)),
            More::Read => self.change(MailChange::Read(true)),
            More::Spam => self.change(MailChange::Spam),
            More::Inbox => self.change(MailChange::Inbox),
            More::Delete => {
                let threads = self.targets();
                let text = count(
                    threads.len(),
                    tr("Delete this conversation for ever? Nobody can bring it back."),
                    tr("Delete {count} conversations for ever? Nobody can bring them back."),
                );
                self.notice = Some(Notice::of(text).with(Offer::Delete(threads)));
                Vec::new()
            }
            More::Unsubscribe => self.unsubscribe(),
            More::CopyText => self.copy_letter(),
            More::Ask => {
                vec![send("os.ask", json!({ "prompt": tr("Summarize this conversation") }))]
            }
        }
    }

    pub fn snooze(&mut self, later: Later) -> Vec<Command> {
        let until = self.times.moment(later);
        self.times.learn([until]);
        self.change(MailChange::Snooze(until))
    }

    /// Changes what is chosen, and goes on with the next conversation when these leave the list.
    pub fn change(&mut self, change: MailChange) -> Vec<Command> {
        let threads = self.targets();
        if threads.is_empty() || self.has_drafts() {
            return Vec::new();
        }
        let leaves = match change {
            MailChange::Read(_) | MailChange::Star(_) => false,
            // A search and `All letters` have them wherever they are.
            _ => self.query.words.trim().is_empty() && self.query.place != MailPlace::All,
        };
        if change == MailChange::Read(false)
            && let Some(open) = self.open.as_mut().filter(|open| threads.contains(&open.thread))
        {
            open.is_seen = true;
        }
        let mut commands = Vec::new();
        if leaves {
            let next = self.next_after(&threads);
            let was_open = self.open.take().is_some();
            self.chosen = next;
            if let Some(next) = next.filter(|_| was_open) {
                commands = self.open_thread(next, false);
            }
        }
        self.marked.clear();
        commands.insert(0, mail(MailAction::Change { threads, change, names: Vec::new() }));
        commands
    }

    /// The first row after these, or the last one before them.
    fn next_after(&self, threads: &[i64]) -> Option<i64> {
        let rows = &self.list.rows;
        let last = rows.iter().rposition(|row| threads.contains(&row.thread))?;
        let stays = |row: &&os_core::mail::MailRow| !threads.contains(&row.thread);
        let next = rows[last..].iter().find(stays);
        next.or_else(|| rows[..last].iter().rev().find(stays)).map(|row| row.thread)
    }

    /// What the line at the bottom says after a change, with the way back.
    pub fn tell_change(&mut self, change: &MailChange, number: usize, undo: Option<i64>) {
        let text = match change {
            // The person sees these in the row.
            MailChange::Read(_) | MailChange::Star(_) => return,
            MailChange::Archive => count(number, tr("Archived"), tr("{count} archived")),
            MailChange::Inbox => tr("Moved to the inbox").into(),
            MailChange::Spam => count(number, tr("Marked as spam"), tr("{count} marked as spam")),
            MailChange::Trash => {
                count(number, tr("Moved to the trash"), tr("{count} moved to the trash"))
            }
            MailChange::Move(folder) => {
                let folders = self.accounts.iter().flat_map(|it| &it.folders);
                let name = folders.filter(|it| it.id == *folder).map(|it| it.name.as_str()).next();
                tr_with("Moved to {folder}", &[("folder", &name.unwrap_or_default())])
            }
            MailChange::Snooze(until) => {
                tr_with("Comes back: {time}", &[("time", &self.times.long(*until))])
            }
            MailChange::Delete => tr("Deleted for ever").into(),
        };
        let notice = Notice::of(text);
        self.notice = Some(match undo {
            Some(undo) => notice.with(Offer::Undo(undo)),
            None => notice,
        });
    }

    /// The button of the line at the bottom.
    pub fn take_offer(&mut self) -> Vec<Command> {
        let Some(offer) = self.notice.take().and_then(|notice| notice.offer) else {
            return Vec::new();
        };
        match offer {
            Offer::Undo(change) => vec![mail(MailAction::Undo { change })],
            Offer::Unsend(draft) => vec![mail(MailAction::Unsend { draft })],
            Offer::Go(url) => vec![browse(&url)],
            Offer::ShowFile(path) => vec![send("os.open", opens_path(&path, false))],
            Offer::OldDraft(draft) => self.bring_back(*draft),
            Offer::Drop(drafts) => {
                self.marked.clear();
                self.chosen = None;
                drafts.into_iter().map(|draft| mail(MailAction::DropDraft { draft })).collect()
            }
            Offer::Delete(threads) => {
                self.marked = threads.into_iter().collect();
                self.change(MailChange::Delete)
            }
        }
    }

    /// The person typed when something should happen.
    pub fn type_time(&mut self, msg: &Message) -> Vec<Command> {
        if let Some(value) = msg.text("value") {
            self.typed_time = value.into();
        }
        let is_done = msg.payload["submit"] == true || msg.text("arg") == Some("set");
        let Some(later) = self.times.typed(&self.typed_time).filter(|_| is_done) else {
            return Vec::new();
        };
        self.typed_time.clear();
        match self.asks_time.take() {
            Some(TimeFor::Snooze) => self.snooze(later),
            Some(TimeFor::Send) => {
                let at_ms = self.times.moment(later);
                self.send(at_ms)
            }
            None => Vec::new(),
        }
    }
}

impl Offer {
    /// Whether it only brings back what was there before, so that a key can do it.
    pub fn goes_back(&self) -> bool {
        matches!(self, Offer::Undo(_) | Offer::Unsend(_) | Offer::OldDraft(_))
    }

    pub fn in_words(&self) -> &'static str {
        match self {
            Offer::Undo(_) | Offer::OldDraft(_) => tr("Undo"),
            Offer::Unsend(_) => tr("Take it back"),
            Offer::Go(_) => tr("Open it anyway"),
            Offer::ShowFile(_) => tr("Open"),
            Offer::Drop(_) => tr("Throw away"),
            Offer::Delete(_) => tr("Delete for ever"),
        }
    }
}

/// Opens a web page in the Browser, where its address stands at the top.
pub fn browse(url: &str) -> Command {
    let go = json!({ "msg_type": "go", "payload": { "value": url } });
    send("os.open", json!({ "app": BROWSER_ID, "message": go }))
}

fn count(number: usize, one: &str, many: &str) -> String {
    if number == 1 { one.into() } else { fill(many, &[("count", &number)]) }
}

fn menu(id: &str, label: &str, items: Vec<String>) -> UiNode {
    UiNode::Menu { id: id.into(), label: label.into(), items, icons: Vec::new() }
}

fn more_in_words(act: More) -> &'static str {
    match act {
        More::Unread => tr("Mark as unread (U)"),
        More::Read => tr("Mark as read (U)"),
        More::Spam => tr("This is spam (!)"),
        More::Inbox => tr("Move to the inbox"),
        More::Delete => tr("Delete for ever"),
        More::Unsubscribe => tr("Unsubscribe"),
        More::CopyText => tr("Copy the text"),
        More::Ask => tr("Ask the agent for a summary"),
    }
}
