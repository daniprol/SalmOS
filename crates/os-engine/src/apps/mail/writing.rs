//! A letter that the person writes. Every pause keeps it, so nothing is lost when the window closes.

use os_core::mail::{Draft, MailPlace};
use os_core::{Command, MailAction, Message, tr};

use super::model::{Asked, Model, Notice, Open, Page, mail};
use super::people::Finding;

#[derive(Default)]
pub struct Writing {
    pub draft: Draft,
    /// As it was at first. When the person closes it like that, nobody needs it.
    first: Draft,
    pub shows_copies: bool,
    /// Only one save is on its way at a time, so that an old one never comes after a new one.
    pub saving: Asked,
    /// It was sent or thrown away before its first save had a number, so that one is not needed.
    is_dropped: bool,
    pub finding: Finding,
    pub files: Option<FilePicker>,
    /// A file that waits until the letter is on the disk.
    waits: Option<String>,
    /// Why the person may not want to send it yet. The next press on Send does it.
    pub doubt: Option<String>,
}

/// Choosing a file of the workspace.
#[derive(Default)]
pub struct FilePicker {
    pub words: String,
    pub paths: Vec<String>,
    /// The words that `paths` are for.
    pub answered: String,
}

impl Writing {
    pub fn new(draft: Draft) -> Self {
        let shows_copies = !draft.cc.is_empty() || !draft.bcc.is_empty();
        Writing { first: draft.clone(), draft, shows_copies, ..Writing::default() }
    }

    /// Whether it is about the conversation that is open.
    pub fn answers(&self, open: &Open) -> bool {
        let letter = self.draft.answers.or(self.draft.forwards);
        letter.is_some_and(|letter| open.letters.iter().any(|it| it.id == letter))
    }

    /// Nobody wrote anything in it that they could miss.
    fn is_empty(&self) -> bool {
        let Draft { to, cc, bcc, subject, body, files, .. } = &self.draft;
        let is_blank = [to, cc, bcc, subject, body].iter().all(|text| text.trim().is_empty());
        let is_untouched =
            Draft { id: self.first.id, ..self.draft.clone() } == self.first && !self.draft.by_agent;
        files.is_empty() && is_blank || is_untouched && self.first.answers.is_some()
    }

    /// Keeps what is there now, or as soon as the last save is done.
    pub fn save(&mut self) -> Vec<Command> {
        let draft = &self.draft;
        let save = || mail(MailAction::KeepDraft { draft: draft.clone() });
        self.saving.begin().then(save).into_iter().collect()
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
        self.write(draft)
    }

    /// Shows a letter to write on.
    pub fn write(&mut self, draft: Draft) -> Vec<Command> {
        let commands = self.leave_for(Page::Letters);
        self.page = Page::Write(Box::new(Writing::new(draft)));
        commands
    }

    /// Answers the open letter.
    pub fn answer(&mut self, all: bool) -> Vec<Command> {
        let letter = self.last_letter().map(|letter| letter.id);
        letter.map(|letter| mail(MailAction::Answer { letter, all })).into_iter().collect()
    }

    /// Answers a conversation of the list, as soon as its letters are here.
    pub fn answer_row(&mut self, thread: i64) -> Vec<Command> {
        if self.open.as_ref().is_some_and(|open| open.thread == thread && !open.letters.is_empty())
        {
            return self.answer(false);
        }
        self.answers_next = Some(thread);
        self.show(thread)
    }

    pub fn forward(&mut self) -> Vec<Command> {
        let letter = self.last_letter().map(|letter| letter.id);
        letter.map(|letter| mail(MailAction::Forward { letter })).into_iter().collect()
    }

    /// Takes the letter off the screen. It is among the drafts, unless there is nothing in it.
    pub fn put_away(&mut self) -> Vec<Command> {
        let Page::Write(writing) = std::mem::take(&mut self.page) else { return Vec::new() };
        let mut writing = *writing;
        if writing.is_empty() {
            return self.drop_writing(writing);
        }
        if writing.saving.is_busy() {
            self.leaving.push(writing);
            return Vec::new();
        }
        // It was never changed, or all of it is on the disk.
        match writing.draft.id {
            0 => {
                let commands = writing.save();
                self.leaving.push(writing);
                commands
            }
            _ => Vec::new(),
        }
    }

    fn drop_writing(&mut self, mut writing: Writing) -> Vec<Command> {
        match writing.draft.id {
            0 if writing.saving.is_busy() => {
                writing.is_dropped = true;
                self.leaving.push(writing);
                Vec::new()
            }
            0 => Vec::new(),
            draft => vec![mail(MailAction::DropDraft { draft })],
        }
    }

    /// The person threw it away.
    pub fn throw_away(&mut self) -> Vec<Command> {
        let Page::Write(writing) = std::mem::take(&mut self.page) else { return Vec::new() };
        let had_words = !writing.is_empty();
        let old = writing.draft.clone();
        let commands = self.drop_writing(*writing);
        if had_words && old.files.is_empty() {
            let draft = Box::new(Draft { id: 0, ..old });
            let notice = Notice::of(tr("Thrown away"));
            self.notice = Some(notice.with(super::model::Offer::OldDraft(draft)));
        }
        commands
    }

    /// Undo after an agent changed a letter, or after it was thrown away.
    pub fn bring_back(&mut self, draft: Draft) -> Vec<Command> {
        match self.writing().filter(|writing| writing.draft.id == draft.id) {
            Some(writing) => writing.draft = draft,
            None => {
                let commands = self.write(draft);
                let saves = self.writing().map(Writing::save).unwrap_or_default();
                return [commands, saves].concat();
            }
        }
        self.writing().map(Writing::save).unwrap_or_default()
    }

    /// It is on its way to its receivers, and the window goes on without it.
    pub fn after_send(&mut self) {
        if let Page::Write(writing) = std::mem::take(&mut self.page)
            && writing.draft.id == 0
            && writing.saving.is_busy()
        {
            // The outbox has its own copy.
            self.leaving.push(Writing { is_dropped: true, ..*writing });
        }
    }

    /// A save is done, or failed when there is no draft in the answer.
    pub fn take_saved(&mut self, sent: &Draft, kept: Option<Draft>) -> Vec<Command> {
        let is_it = |it: &Writing| it.saving.is_busy() && it.draft.id == sent.id;
        let on_screen = matches!(&self.page, Page::Write(writing) if is_it(writing));
        let at = self.leaving.iter().position(is_it);
        // Two new letters have no number yet. The one that left was there first.
        let mut left = at.map(|at| self.leaving.remove(at));
        let writing = match &mut left {
            Some(left) => left,
            None if on_screen => match self.writing() {
                Some(writing) => writing,
                None => return Vec::new(),
            },
            None => return Vec::new(),
        };
        let is_old = writing.saving.end();
        let Some(kept) = kept else { return Vec::new() };
        writing.draft.id = kept.id;
        writing.draft.files = kept.files;
        let mut commands = Vec::new();
        if writing.is_dropped {
            commands.push(mail(MailAction::DropDraft { draft: kept.id }));
        } else if is_old {
            commands = writing.save();
        }
        if let Some(path) = writing.waits.take() {
            commands.push(mail(MailAction::AttachFile { draft: kept.id, path }));
        }
        if let Some(left) = left.filter(|left| left.saving.is_busy()) {
            self.leaving.push(left);
        }
        if self.query.place == MailPlace::Drafts {
            commands.extend(self.load_list());
        }
        commands
    }

    /// The person or an agent chose a file for the letter on the screen.
    pub fn attach(&mut self, path: &str) -> Vec<Command> {
        let Some(writing) = self.writing() else { return Vec::new() };
        writing.files = None;
        match writing.draft.id {
            0 => {
                writing.waits = Some(path.into());
                writing.save()
            }
            draft => vec![mail(MailAction::AttachFile { draft, path: path.into() })],
        }
    }

    /// Files whose names have these words.
    pub fn look_for_files(&mut self, msg: &Message) -> Vec<Command> {
        let Some(picker) = self.writing().and_then(|writing| writing.files.as_mut()) else {
            return Vec::new();
        };
        picker.words = msg.text("value").unwrap_or_default().into();
        if picker.words.trim().is_empty() {
            picker.paths.clear();
            return Vec::new();
        }
        vec![Command::FindFiles { path: ".".into(), words: picker.words.clone() }]
    }

    pub fn show_found_files(&mut self, found: &serde_json::Value) {
        let picker = self.writing().and_then(|writing| writing.files.as_mut());
        let Some(picker) = picker.filter(|picker| found["words"] == *picker.words) else { return };
        let files = found["found"].as_array().into_iter().flatten();
        let is_file = |it: &&serde_json::Value| it["is_dir"] != true && it["line"].is_null();
        let paths = files.filter(is_file).filter_map(|it| it["path"].as_str().map(String::from));
        picker.paths = paths.take(50).collect();
        picker.answered.clone_from(&picker.words);
    }
}
