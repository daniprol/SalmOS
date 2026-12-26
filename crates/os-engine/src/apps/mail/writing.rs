//! A letter that the person writes: opening one, putting it away, and bringing it back. How it gets to
//! the disk is in `saving`.

use std::collections::BTreeSet;

use os_core::mail::Draft;
use os_core::{Command, MailAction, tr};

use super::files::FilePicker;
use super::model::{Model, Next, Notice, Offer, Open, Page, mail};
use super::people::Finding;

/// Stands for the subject and the body among the lines that an agent wrote.
pub const TEXT: &str = "text";

#[derive(Default)]
pub struct Writing {
    pub draft: Draft,
    /// Tells letters apart that have no id yet.
    pub number: usize,
    pub shows_copies: bool,
    /// The save that is on its way. There is only one at a time, so an old one never comes after a new
    /// one.
    pub on_way: Option<Draft>,
    /// As it is on the disk. `None` when it isn't, or when nobody knows.
    pub kept: Option<Draft>,
    /// The engine made it as an answer, and nobody has written in it.
    pub is_untouched: bool,
    /// It was sent or thrown away before its first save had an id, so that one is not needed.
    pub is_dropped: bool,
    pub finding: Finding,
    pub files: Option<FilePicker>,
    /// A file that waits until the letter is on the disk.
    pub waits: Option<String>,
    pub doubt: Option<Doubt>,
    /// `to`, `cc`, `bcc` and [`TEXT`], as far as an agent wrote them and the person didn't since.
    pub by_agent: BTreeSet<&'static str>,
}

/// Why the person may not want to send it yet. The next press on Send does it.
pub struct Doubt {
    pub text: String,
    /// When they wanted to send it.
    pub at_ms: u64,
}

impl Writing {
    pub fn new(draft: Draft) -> Self {
        // Nobody knows anymore which lines the agent wrote, so it can be all.
        let lines = [("to", &draft.to), ("cc", &draft.cc), ("bcc", &draft.bcc)];
        let lines = lines.into_iter().filter(|(_, text)| !text.is_empty()).map(|(name, _)| name);
        let by_agent = lines.chain([TEXT]).filter(|_| draft.by_agent).collect();
        Writing { draft, by_agent, ..Writing::default() }
    }

    /// One that comes from the disk.
    pub fn kept(draft: Draft) -> Self {
        Writing { kept: Some(draft.clone()), ..Writing::new(draft) }
    }

    /// Whether it is about the conversation that is open.
    pub fn answers(&self, open: &Open) -> bool {
        let letter = self.draft.answers.or(self.draft.forwards);
        letter.is_some_and(|letter| open.letters.iter().any(|it| it.id == letter))
    }

    /// Nobody wrote anything in it that they could miss.
    pub fn is_empty(&self) -> bool {
        let Draft { to, cc, bcc, subject, body, files, .. } = &self.draft;
        let is_blank = [to, cc, bcc, subject, body].iter().all(|text| text.trim().is_empty());
        files.is_empty() && (is_blank || self.is_untouched)
    }

    /// The person has written this line, so they know what is in it.
    pub fn is_read(&mut self, line: &str) {
        self.by_agent.remove(line);
        self.draft.by_agent = !self.by_agent.is_empty();
    }
}

impl Model {
    pub fn writing(&mut self) -> Option<&mut Writing> {
        match &mut self.page {
            Page::Write(writing) => Some(writing),
            _ => None,
        }
    }

    pub fn write_new(&mut self, to: &str) -> Vec<Command> {
        let draft = Draft { account: self.usual_account(), to: to.into(), ..Draft::default() };
        self.write(Writing::new(draft))
    }

    /// Shows a letter to write on.
    pub fn write(&mut self, writing: Writing) -> Vec<Command> {
        let commands = self.leave_for(Page::Letters);
        self.letters_begun += 1;
        self.page = Page::Write(Box::new(Writing { number: self.letters_begun, ..writing }));
        commands
    }

    /// Begins an answer to the letter that is open, or to the chosen conversation as soon as its letters
    /// are here.
    pub fn begin(&mut self, next: Next) -> Vec<Command> {
        if let Some(letter) = self.last_letter().map(|letter| letter.id) {
            return vec![mail(match next {
                Next::Reply => MailAction::Answer { letter, all: false },
                Next::ReplyAll => MailAction::Answer { letter, all: true },
                Next::Forward => MailAction::Forward { letter },
            })];
        }
        let Some(thread) = self.chosen.filter(|_| !self.has_drafts()) else { return Vec::new() };
        let commands = self.show(thread);
        self.begins = Some((thread, next));
        commands
    }

    /// The same for a row of the list.
    pub fn begin_row(&mut self, thread: i64, next: Next) -> Vec<Command> {
        if self.open.as_ref().is_some_and(|open| open.thread != thread) {
            self.open = None;
        }
        self.chosen = Some(thread);
        self.begin(next)
    }

    /// Takes the letter off the screen. It is among the drafts, unless there is nothing in it.
    pub fn put_away(&mut self) -> Vec<Command> {
        let mut commands = self.save_left();
        match std::mem::take(&mut self.page) {
            Page::Write(writing) if writing.is_empty() => {
                commands.extend(self.drop_writing(*writing));
            }
            Page::Write(mut writing) => {
                commands.extend(writing.save());
                if !writing.is_kept() {
                    self.leaving.push(*writing);
                }
            }
            _ => {}
        }
        commands
    }

    fn drop_writing(&mut self, writing: Writing) -> Vec<Command> {
        match writing.draft.id {
            0 => {
                if writing.on_way.is_some() {
                    self.leaving.push(Writing { is_dropped: true, ..writing });
                }
                Vec::new()
            }
            draft => vec![mail(MailAction::DropDraft { draft })],
        }
    }

    /// The person threw it away.
    pub fn throw_away(&mut self) -> Vec<Command> {
        let Page::Write(writing) = std::mem::take(&mut self.page) else { return Vec::new() };
        let (had_words, number, old) = (!writing.is_empty(), writing.number, writing.draft.clone());
        let commands = self.drop_writing(*writing);
        if had_words && old.files.is_empty() {
            let draft = Box::new(Draft { id: 0, ..old });
            let notice = Notice::of(tr("Thrown away"));
            self.notice = Some(notice.with(Offer::OldDraft { draft, number }));
        }
        commands
    }

    /// Undo after an agent changed a letter, or after it was thrown away.
    pub fn bring_back(&mut self, old: Draft, number: usize) -> Vec<Command> {
        let is_it = |it: &Writing| it.number == number && !it.is_dropped;
        let mut commands = Vec::new();
        if !matches!(&self.page, Page::Write(writing) if is_it(writing)) {
            // It may have left the screen, with a save that is still on its way.
            let left = self.leaving.iter().position(is_it).map(|at| self.leaving.remove(at));
            let on_way = left.is_some();
            commands = self.write(left.unwrap_or_else(|| Writing::new(old.clone())));
            if on_way && let Some(writing) = self.writing() {
                writing.number = number;
            }
        }
        if let Some(writing) = self.writing() {
            let Draft { id, files, .. } = std::mem::take(&mut writing.draft);
            let Writing { draft, by_agent, .. } = Writing::new(Draft { id, files, ..old });
            (writing.draft, writing.by_agent, writing.doubt) = (draft, by_agent, None);
            commands.extend(writing.save());
        }
        commands
    }

    /// It is on its way to its receivers, and the window goes on without it.
    pub fn after_send(&mut self) {
        if let Page::Write(writing) = std::mem::take(&mut self.page)
            && writing.draft.id == 0
            && writing.on_way.is_some()
        {
            // The outbox has its own copy.
            self.leaving.push(Writing { is_dropped: true, ..*writing });
        }
    }
}
