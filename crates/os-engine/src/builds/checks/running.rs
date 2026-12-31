//! An app that runs without a desktop, for somebody who is not a person. Its commands are carried out
//! at once, in [`super::commands`], and time only goes on when somebody waits.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::rc::Rc;
use std::time::Instant;

use os_core::{Actor, AppState, Capability, Message, OsError, UiNode};
use serde_json::{Value, json};

use super::stage::{Clock, Stage, in_words};
use super::tested::{Code, Tested};
use crate::builds::code::{Files, remembered};
use crate::builds::room::Room;
use crate::desktop::{SHOWN, check_view};
use crate::drawer::memory;

/// How many messages in a row can lead to each other, and how many can follow from one, as on the
/// desktop.
const MAX_CHAIN: usize = 100;
const MAX_MESSAGES: usize = 2_000;
/// How many different views are kept for the caller.
const MAX_VIEWS: usize = 50;

/// Something that the person would see as an error on the window.
pub enum Trouble {
    /// The app said so with `cmd.error`.
    Reported(String),
    /// A command did not work, and this is its name.
    Failed(String, OsError),
}

pub struct Running {
    pub id: String,
    pub files: Rc<Files>,
    pub app: Tested,
    /// What it is made from, to start it again.
    pub code: Code,
    pub capabilities: Vec<Capability>,
    /// The list `app.messages`.
    pub listed: Vec<String>,
    pub room: Room,
    pub clock: Clock,
    /// When each goes off, in the order in which they were made.
    pub timers: Vec<(u64, Message)>,
    /// Each with the number of messages that led to it.
    pub queue: VecDeque<(Message, usize)>,
    /// What shell commands print, by the command, and what the agent answers.
    pub shell_answers: BTreeMap<String, Value>,
    pub agent_answers: VecDeque<String>,
    /// What the tools of outside services answer, by their ids.
    pub service_answers: BTreeMap<String, Value>,
    /// What websites give, by the address.
    pub fetch_answers: BTreeMap<String, Value>,
    /// The title and the text of what the app told the person last.
    pub notified: Option<(String, String)>,
    /// The event that it told last, with its fields.
    pub told: Option<(String, Value)>,
    /// What it opened last in another app, and at which line.
    pub opened: Option<(String, Option<usize>)>,
    /// The documents that it asked for, by their paths.
    pub documents: BTreeSet<String>,
    /// The name of the part that shows now, and not the whole app.
    pub part: Option<String>,
    pub troubles: Vec<Trouble>,
    pub view: UiNode,
    /// All views since the caller took them.
    pub views: Vec<UiNode>,
    /// The model, the view and the time when it was loaded.
    pub first: (AppState, UiNode, u64),
    /// Nothing runs after this moment.
    pub ends: Instant,
}

impl Running {
    /// Starts again: with the first model, in a clean folder, with nothing left of what happened but
    /// what the code keeps outside of the model, see [`Running::reload`]. `with_samples` says whether
    /// the practice files are there.
    pub fn restart(
        &mut self,
        stage: &Stage,
        with_samples: bool,
        ends: Instant,
    ) -> Result<(), String> {
        let practice = if with_samples { &*self.files } else { &Files::new() };
        let room = Room::fresh(stage.folder, practice);
        self.room = room.map_err(|error| error.to_string())?;
        self.clock.set(self.first.2);
        self.ends = ends;
        self.shell_answers.clear();
        self.agent_answers.clear();
        self.service_answers.clear();
        self.fetch_answers.clear();
        self.views.clear();
        self.open(remembered(practice)?)
    }

    /// Closes the window and opens a new one. Only the files and what the app remembers are still there.
    pub fn reopen(&mut self) -> Result<(), String> {
        let data = memory::remembered(self.app.app()).into();
        self.reload()?;
        self.open(Some(data))
    }

    /// Shows a part of the app as another window does. A part opens like a new window, and later it only hears what to
    /// show.
    pub fn show_part(&mut self, name: &str, show: &str) -> Result<(), String> {
        if !self.app.app().parts().contains_key(name) {
            return Err(format!("`app.parts` has no `{name}`"));
        }
        if self.part.as_deref() != Some(name) {
            self.reopen()?;
            self.app.app_mut().view_as(name).map_err(|error| error.to_string())?;
            self.part = Some(name.into());
        }
        let shown = json!({ "part": name, "show": show });
        self.send(Message::new(Actor::System, &self.id, SHOWN, shown))
    }

    /// Runs the code again, so that its variables have their first values.
    pub fn reload(&mut self) -> Result<(), String> {
        let explain = |error: OsError| in_words(&self.files, &self.id, &error.to_string());
        // A program keeps nothing beside its model.
        if !matches!(self.code, Code::Program(_)) {
            (self.app, _) = self.code.load(&self.id, &self.clock).map_err(explain)?;
        }
        Ok(())
    }

    fn open(&mut self, remembered: Option<Value>) -> Result<(), String> {
        let (state, mut view, _) = self.first.clone();
        self.app.app_mut().restore(&state).map_err(|error| error.to_string())?;
        if let Some(data) = remembered {
            memory::recall(self.app.app_mut(), &data).map_err(|error| error.to_string())?;
            let shown = self.app.try_view();
            view = shown.map_err(|error| in_words(&self.files, &self.id, &error.to_string()))?;
        }
        self.timers.clear();
        self.queue.clear();
        self.troubles.clear();
        self.notified = None;
        self.told = None;
        self.opened = None;
        self.documents.clear();
        self.part = None;
        self.show(view)?;
        self.announce_changed_files(0);
        self.announce_opened();
        if self.queue.is_empty() { Ok(()) } else { self.settle() }
    }

    /// Lets a message happen with everything that follows from it.
    pub fn send(&mut self, message: Message) -> Result<(), String> {
        self.queue.push_back((message, 0));
        self.settle()
    }

    /// Lets time go by. Timers go off in their order.
    pub fn wait(&mut self, ms: u64) -> Result<(), String> {
        let until = self.clock.get().saturating_add(ms);
        loop {
            let due = self.timers.iter().enumerate().map(|(index, (due, _))| (*due, index)).min();
            let Some((due, index)) = due.filter(|(due, _)| *due <= until) else { break };
            self.clock.set(due);
            let (_, message) = self.timers.remove(index);
            self.queue.push_back((message, 1));
            self.settle()?;
        }
        self.clock.set(until);
        self.look()
    }

    pub fn model(&self) -> Value {
        self.app.app().state_json()
    }

    /// The text of a file in the workspace. `None` when there is none.
    pub fn file(&self, path: &str) -> Result<Option<String>, String> {
        let workspace = self.room.workspace();
        let text = workspace.exists(path).then(|| workspace.read(path)).transpose();
        text.map_err(|error| error.to_string())
    }

    pub fn words_for(&self, trouble: &Trouble) -> String {
        match trouble {
            Trouble::Reported(text) => in_words(&self.files, &self.id, text),
            Trouble::Failed(command, error) => {
                format!("{command}: {}", in_words(&self.files, &self.id, &error.to_string()))
            }
        }
    }

    fn settle(&mut self) -> Result<(), String> {
        let result = self.empty_queue();
        self.queue.clear();
        result.and_then(|()| self.look())
    }

    fn empty_queue(&mut self) -> Result<(), String> {
        let mut handled = 0;
        while let Some((message, depth)) = self.queue.pop_front() {
            handled += 1;
            if depth > MAX_CHAIN || handled > MAX_MESSAGES {
                let limit = if depth > MAX_CHAIN { MAX_CHAIN } else { MAX_MESSAGES };
                let name = &message.msg_type;
                return Err(format!(
                    "stopped after {limit} messages that caused each other, at `{name}`"
                ));
            }
            if Instant::now() > self.ends {
                return Err("this takes too long. Does a timer or a loop never end?".into());
            }
            let commands = self.app.try_update(&message).map_err(|error| {
                let error = in_words(&self.files, &self.id, &error.to_string());
                match depth {
                    0 => error,
                    _ => format!("while it handled `{}`: {error}", message.msg_type),
                }
            })?;
            for command in commands {
                self.run(&message, command, depth)?;
            }
        }
        Ok(())
    }

    /// Makes the view again.
    pub fn look(&mut self) -> Result<(), String> {
        let view = self.app.try_view();
        self.show(view.map_err(|error| in_words(&self.files, &self.id, &error.to_string()))?)
    }

    /// Checks a view as the desktop does, and keeps it for the caller.
    fn show(&mut self, view: UiNode) -> Result<(), String> {
        check_view(&view, &self.id, &self.capabilities, true)
            .map_err(|error| in_words(&self.files, &self.id, &error.to_string()))?;
        if self.views.len() < MAX_VIEWS && self.views.last() != Some(&view) {
            self.views.push(view.clone());
        }
        self.view = view;
        Ok(())
    }
}
