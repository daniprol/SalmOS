//! [`Runtime::handle`]: one message, from the event bus to the commands that it makes.
//!
//! The steps, in order: put the message on the bus, give `os.` messages to the desktop, give all
//! others to the app's `update`, record what changed in the history, and send the commands that
//! `update` returned through the gate.

use os_core::{Actor, AppState, Capability, Command, EventRecord, Message, OsError, tr_with};

use super::bus::take_pixels;
use super::{Cause, Runtime, settings};
use crate::desktop::BAR_ID;
use crate::effects::{Request, UNLOGGED};
use crate::history::{Author, Step};
use crate::wall::crashed;

impl Runtime {
    /// Makes one message happen. What follows from it waits in the queue.
    pub(crate) fn handle(&mut self, mut message: Message, origin: Cause) -> Result<(), OsError> {
        // These go straight to a program or a page, and never on the event bus.
        match message.msg_type.as_str() {
            "os.type" => return self.type_in_program(&message),
            "os.touch" => return self.touch_page(&message),
            // It can be a letter.
            "os.hand_over" => return self.hand_over(&message),
            settings::SECRET => return self.keep_secret(message),
            _ => {}
        }
        if matches!(message.actor, Actor::Remote(_))
            && self.window_around(&message.window_id).is_some()
        {
            return Err(OsError::Denied("this part of the window is only for its person".into()));
        }
        self.follow_main(&message.window_id);
        self.merge_typing(&mut message);
        if !message.msg_type.starts_with("os.") {
            message.window_id = self.who_hears(&message.window_id);
        }
        let picture = take_pixels(&mut message);
        let event = self.put_on_bus(message)?;
        let message = &event.message;
        if message.msg_type.starts_with("os.") {
            let run = match origin {
                Cause::Action(run) => run,
                Cause::Handed(step) => step.run,
                Cause::PartOf(step) => step.and_then(|step| step.run),
                Cause::Timer => None,
            };
            return self.handle_os_message(message, run);
        }

        let is_action = matches!(origin, Cause::Action(_));
        // Whatever happens in a trial is not in the history, and can't end the undone future.
        let is_trial = self.is_trial(&message.window_id);
        if is_action && !is_trial {
            self.check_moment(&message.actor)?;
        }
        // Before the app has it: another agent can look at the window while a question is open.
        let run = match &origin {
            Cause::Action(run) => run.as_deref(),
            Cause::Handed(step) => step.run.as_deref(),
            Cause::Timer | Cause::PartOf(_) => None,
        };
        let is_new = matches!(origin, Cause::Action(_) | Cause::Handed(_));
        self.mark_written(message, run);
        let run_of_agent = run.map(String::from);
        let code_was_patched = self.runs_agent_code(&message.window_id);
        let title = self.app(&message.window_id).map_or("", |app| app.title());
        let step = self.step_for(origin, &event, title);

        // The model is in the main window, also when a second view with code of its own hears the message.
        let keeper = self.main_of(&message.window_id).unwrap_or(message.window_id.clone());
        let moment = self.work_goes_on(&keeper, run_of_agent.as_deref());
        let before = self.app_mut(&keeper)?.snapshot();
        let app = self.app_mut(&message.window_id)?;
        let capabilities = app.capabilities();
        let mut received = message.clone();
        if let Some(pixels) = picture {
            received.payload["picture"]["pixels"] = pixels;
        }
        let commands = app.update(received);
        if let Some(reason) = app.crash() {
            return self.forget_crash(&message.window_id, &keeper, &before, &reason);
        }
        self.give_to_main(&message.window_id)?;
        let after = self.app_mut(&keeper)?.snapshot();

        let changed = before != after;
        if changed {
            if !is_trial {
                self.record_if_undoable(&event, &keeper, step.as_ref(), before, after)?;
            }
            self.windows.grow(&keeper);
            self.work_went_on(&keeper, message, moment);
        }
        if is_new {
            self.after_action(message, changed);
        }
        self.submit_all(commands, message, code_was_patched, step, &capabilities);
        self.close_when_saved(&message.window_id)
    }

    /// Puts the message on the event bus, without the words of a private app. Some messages are
    /// not worth remembering: the view that an agent asks for, what it says about a place in a window, what the person selected when they want ideas,
    /// and the system's own routine work.
    fn put_on_bus(&mut self, message: Message) -> Result<EventRecord, OsError> {
        let is_routine =
            message.actor == Actor::System && UNLOGGED.contains(&message.msg_type.as_str());
        if matches!(
            message.msg_type.as_str(),
            "os.look" | "os.suggest" | "os.show_changes" | "os.remark"
        ) || is_routine
        {
            return Ok(self.unlogged(message));
        }
        self.log_without_words(message)
    }

    /// The step of the history that this message belongs to. `None` for the result of a command that
    /// the OS itself started, which nobody wants to undo.
    fn step_for(&self, origin: Cause, event: &EventRecord, title: &str) -> Option<Step> {
        match origin {
            Cause::Action(run) => {
                let by = Author { actor: event.message.actor.clone(), run };
                let why = self.why(&by);
                Some(Step { why, run: by.run, ..Step::new(event, title, false) })
            }
            Cause::Timer => Some(self.history.timer_step(event, title)),
            Cause::Handed(step) => Some(step),
            Cause::PartOf(step) => step,
        }
    }

    /// Records the change of the model in the history, if it has a step and the app wants its
    /// model undone. The taskbar is never undone.
    fn record_if_undoable(
        &mut self,
        event: &EventRecord,
        keeper: &str,
        step: Option<&Step>,
        before: AppState,
        after: AppState,
    ) -> Result<(), OsError> {
        let Some(step) = step else {
            return Ok(());
        };
        // A part is not saved, so later there may be no app that could take it back.
        let undoes_model = self.app(keeper).is_some_and(|app| app.undoes_model())
            && self.window_around(keeper).is_none();
        if !undoes_model || event.message.window_id == BAR_ID {
            return Ok(());
        }
        self.history.record_app(self.store.as_mut(), event, keeper, step, before, after)
    }

    /// What follows when somebody did something new in a window.
    fn after_action(&mut self, message: &Message, changed: bool) {
        // A person who uses the window wants to keep it open.
        if !matches!(message.actor, Actor::Agent(_))
            && let Some(window) = self.windows.get_mut(&message.window_id)
        {
            window.closes_for = None;
        }
        if changed {
            self.forget_ideas(&message.window_id);
        }
    }

    /// Sends the commands that `update` returned to the gate, each with the actor and the step of
    /// the message that caused it.
    fn submit_all(
        &mut self,
        commands: Vec<Command>,
        message: &Message,
        code_was_patched: bool,
        step: Option<Step>,
        capabilities: &[Capability],
    ) {
        for command in commands {
            let request = Request {
                actor: message.actor.clone(),
                window_id: message.window_id.clone(),
                command,
                code_was_patched,
                step: step.clone(),
                ticket: None,
            };
            self.submit(request, capabilities);
        }
    }

    /// The code of the app crashed at a message. Then that message never happened: the app goes on as it was
    /// before.
    fn forget_crash(
        &mut self,
        window_id: &str,
        keeper: &str,
        before: &AppState,
        reason: &str,
    ) -> Result<(), OsError> {
        self.app_mut(window_id)?.restore(before)?;
        if window_id != keeper {
            self.app_mut(keeper)?.restore(before)?;
        }
        let error = tr_with(
            "The app made a mistake, so that step didn't happen: {reason}",
            &[("reason", &reason)],
        );
        self.set_error(window_id, Some(error));
        Err(OsError::Invalid(crashed(reason)))
    }
}
