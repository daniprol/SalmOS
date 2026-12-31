//! Moves the desktop along its history, and adds to it what is not about an app's own data.

use os_core::{Actor, Change, ChangeKind, Command, Message, OsError, SavedWindow, Timer, tr};
use serde_json::json;

use super::{Author, Step, file_label};
use crate::drawer::read;
use crate::effects::{Request, is_slow_change};
use crate::permissions::is_from_person;
use crate::runtime::{Cause, Runtime};

pub(crate) const HISTORY_CHANGED: &str = "history_changed";

/// The ways to move through the history.
#[derive(Clone, Copy, PartialEq)]
enum Direction {
    Back,
    Forward,
}

impl Runtime {
    pub(crate) fn undo(&mut self) -> Result<(), OsError> {
        self.check_copies()?;
        self.move_one_step(Direction::Back)
    }

    pub(crate) fn redo(&mut self) -> Result<(), OsError> {
        self.check_copies()?;
        self.move_one_step(Direction::Forward)
    }

    /// While the person's files are being copied, the latest step is not in the history yet, and undo would
    /// take back the one before.
    fn check_copies(&self) -> Result<(), OsError> {
        match self.copying {
            0 => Ok(()),
            _ => Err(OsError::Invalid(
                tr("files are still being copied. Try again after that").into(),
            )),
        }
    }

    /// Goes to the moment when the first `position` changes were in effect. Keeps going when a
    /// change fails, and returns the first error.
    pub(crate) fn travel(&mut self, position: usize) -> Result<(), OsError> {
        self.check_copies()?;
        if position > self.history.changes.len() {
            return Err(OsError::Invalid(format!("the history has no position {position}")));
        }
        let mut result = Ok(());
        while self.history.position != position {
            let back = self.history.position > position;
            let direction = if back { Direction::Back } else { Direction::Forward };
            result = result.and(self.apply_next(direction));
        }
        self.announce_changed_files();
        result
    }

    /// Tells the windows that show the history to look again, also after they opened. Called once in a
    /// tick, because the history can change with every key.
    pub(crate) fn announce_history(&mut self) {
        let version = self.history.version;
        let mut ids = Vec::new();
        for window in self.windows.iter_mut() {
            if window.history_seen != version && window.wants(HISTORY_CHANGED) {
                window.history_seen = version;
                ids.push(window.id.clone());
            }
        }
        if ids.is_empty() {
            return;
        }
        // The answer depends on where the desktop is now.
        self.observe();
        for id in ids {
            let message = Message::new(Actor::System, id, HISTORY_CHANGED, json!({}));
            self.enqueue(message, Cause::PartOf(None));
        }
        self.settle_and_show_errors();
    }

    /// One press of undo or redo: every change of one step.
    fn move_one_step(&mut self, direction: Direction) -> Result<(), OsError> {
        let Some(seq) = self.next_seq(direction) else {
            let name = if direction == Direction::Back { "undo" } else { "redo" };
            return Err(OsError::Invalid(format!("there is nothing to {name}")));
        };
        let mut result = Ok(());
        while self.next_seq(direction) == Some(seq) {
            result = result.and(self.apply_next(direction));
        }
        self.announce_changed_files();
        result
    }

    /// The step that the next change in this direction belongs to.
    fn next_seq(&self, direction: Direction) -> Option<u64> {
        let index = match direction {
            Direction::Back => self.history.position.checked_sub(1)?,
            Direction::Forward => self.history.position,
        };
        Some(self.history.changes.get(index)?.seq)
    }

    /// Moves over one change and applies it. The position also moves when the change fails, so
    /// that one lost file can't block the rest.
    fn apply_next(&mut self, direction: Direction) -> Result<(), OsError> {
        let back = direction == Direction::Back;
        let index = if back { self.history.position - 1 } else { self.history.position };
        self.history.position = if back { index } else { index + 1 };
        self.history.goes_on = false;
        self.history.version += 1;

        let Change { window_id, mut kind, run, .. } = self.history.changes[index].clone();
        if let Some(run) = run.filter(|_| back) {
            self.forget_notes_of(&run);
        }
        let result = self.apply_change(&window_id, &mut kind, back);
        if self.history.changes[index].kind != kind {
            self.history.changes[index].kind = kind;
            self.history.save_from(self.store.as_mut(), index)?;
        }
        result
    }

    /// Makes a change happen again, or takes it back. A window that this takes away is in `kind`
    /// afterwards.
    pub(crate) fn apply_change(
        &mut self,
        window_id: &str,
        kind: &mut ChangeKind,
        back: bool,
    ) -> Result<(), OsError> {
        match kind {
            ChangeKind::Reverted { change, .. } => self.apply_change(window_id, change, !back),
            ChangeKind::App { before, after } => {
                self.forget_work_in(window_id, false);
                self.app_mut(window_id)?.restore(if back { before } else { after })?;
                self.forget_ideas(window_id);
                Ok(())
            }
            ChangeKind::WindowClosed { window, timers } if back => {
                self.reopen(window.clone(), timers)
            }
            ChangeKind::WindowOpened { window, timers } if !back => {
                match self.windows.get(&window.id) {
                    Some(_) => Ok(()),
                    None => self.reopen(window.clone(), timers),
                }
            }
            ChangeKind::WindowClosed { window, timers }
            | ChangeKind::WindowOpened { window, timers } => self.take_away(window, timers),
            ChangeKind::WindowPlaced { before, after } => {
                let (from, to) = if back { (after, before) } else { (before, after) };
                self.move_back(window_id, *from, *to);
                Ok(())
            }
            ChangeKind::ThemeChanged { before, after } => {
                let (from, to) = if back { (after, before) } else { (before, after) };
                self.change_theme_back(from, to.clone());
                Ok(())
            }
            ChangeKind::DrawerChanged { app, before, after } => {
                let (from, to) = if back { (after, before) } else { (before, after) };
                self.drawer.put(app, to.as_deref())?;
                if let (Some(from), Some(to)) = (from, to) {
                    self.renew_windows(read(from).1, read(to).1);
                }
                Ok(())
            }
            ChangeKind::SkillChanged { skill, before, after } => {
                self.restore_skill(skill, if back { before } else { after }.as_deref())
            }
            ChangeKind::ServerRemoved { server } if back => self.bring_server_back(server),
            ChangeKind::ServerRemoved { server } => self.take_server_away(server),
            ChangeKind::ChangesKept { app, before, after } => {
                self.put_kept(app, if back { before } else { after })
            }
            ChangeKind::Edited { path, steps, file } => {
                let (path, steps, file) = (path.clone(), std::mem::take(steps), *file);
                self.touch(&ChangeKind::Edited { path: path.clone(), steps: Vec::new(), file });
                let result = self.move_document(&path, &steps, file, back);
                *kind = ChangeKind::Edited { path, steps, file };
                result
            }
            ChangeKind::PathMade { path, kept } => {
                let touched = ChangeKind::PathMade { path: path.clone(), kept: None };
                self.touch(&touched);
                self.workspace.unmake(path, kept, back)
            }
            file_change => {
                self.touch(file_change);
                self.workspace.apply(file_change, back)?;
                if let ChangeKind::FileRenamed { path, new_path } = file_change {
                    let (from, to) = if back { (new_path, path) } else { (path, new_path) };
                    self.move_icons(from, to)?;
                }
                Ok(())
            }
        }
    }

    /// Closes a window and remembers it as it is now, also with what is not in the history, such as
    /// the lines of a terminal.
    fn take_away(
        &mut self,
        saved: &mut SavedWindow,
        timers: &mut Vec<Timer>,
    ) -> Result<(), OsError> {
        let id = saved.id.clone();
        let Some(window) = self.windows.get(&id) else { return Ok(()) };
        (*saved, *timers) = (window.save(), self.store.timers_of(&id)?);
        self.remove_window(&id)
    }

    /// Adds a change that belongs to the step `seq`.
    pub(crate) fn record(
        &mut self,
        seq: u64,
        by: &Author,
        window_id: &str,
        label: String,
        kind: ChangeKind,
    ) -> Result<(), OsError> {
        let change = self.change(seq, by, window_id, label, kind);
        self.history.push(self.store.as_mut(), change)
    }

    fn change(
        &self,
        seq: u64,
        by: &Author,
        window_id: &str,
        label: String,
        kind: ChangeKind,
    ) -> Change {
        let (at_ms, why) = ((self.clock)(), self.why(by));
        let (Author { actor, run }, window_id) = (by.clone(), window_id.into());
        Change { actor, seq, at_ms, window_id, label, why, run, kind }
    }

    pub(crate) fn record_file_change(
        &mut self,
        request: &Request,
        kind: ChangeKind,
    ) -> Result<(), OsError> {
        let seq = request.step.as_ref().map_or(self.last_seq(), |step| step.seq);
        let label = match (&request.command, &request.step) {
            (Command::KeepBranch { .. }, Some(step)) => step.label.clone(),
            _ => file_label(&kind),
        };
        self.touch(&kind);
        // The person allowed it, but it is still the work of the agent or the guest.
        let is_others =
            |step: &&Step| request.ticket.is_some() || matches!(step.actor, Actor::Remote(_));
        let others = request.step.as_ref().filter(is_others);
        let actor = others.map_or(request.acting_as(), |step| step.actor.clone());
        let run = request.run().or_else(|| self.history.run_of_latest(seq)).map(String::from);
        self.file_work_goes_on(run.as_deref(), request, &kind);
        let by = Author { actor, run };
        if is_slow_change(&request.command) {
            let change = self.change(seq, &by, &request.window_id, label, kind);
            return self.history.insert(self.store.as_mut(), change);
        }
        let change = self.change(seq, &by, &request.window_id, label, kind);
        let is_typed = matches!(request.command, Command::EditDocument { seen: Some(_), .. });
        if is_typed && self.history.go_on_typing(self.store.as_mut(), &change)? {
            return Ok(());
        }
        self.history.push(self.store.as_mut(), change)
    }

    /// Refuses a change by an agent or a guest that would end the undone future. A guest may end it
    /// when all of it is their own, so that they can take back a word and write another one.
    pub(crate) fn check_moment(&self, actor: &Actor) -> Result<(), OsError> {
        if !self.history.keeps_future() {
            return Ok(());
        }
        match actor {
            Actor::Remote(_) if !self.history.is_future_of(actor) => Err(OsError::Denied(
                tr("nobody could redo what was undone after that. Redo it first, or wait until the \
                    person who shares this desktop goes on")
                .into(),
            )),
            Actor::Agent(_) if !is_from_person(actor) => Err(in_the_past()),
            _ => Ok(()),
        }
    }
}

/// What agents and timers hear when they want to change something at the wrong moment.
pub(crate) fn in_the_past() -> OsError {
    OsError::Denied(
        "the person went back in the history and can still redo what they undid. Nothing else can \
         change until they go forward again, or do something new"
            .into(),
    )
}
