//! The commands that only hand something to another part of the OS: messages, timers, requests for the
//! agent, notices for the person, and errors.

use std::collections::BTreeMap;

use os_core::{Command, Message, OsError, Source, Tells};
use serde_json::{Value, json};

use super::{Outcome, Request};
use crate::apps::BROWSER_ID;
use crate::desktop::DESKTOP_ID;
use crate::harness::{AgentPrompt, cut_middle};
use crate::origin::add_all;
use crate::permissions::is_from_person;
use crate::runtime::{Cause, MAX_TIMERS, Runtime};

/// How much of the output of a command the agent gets, in bytes.
const MAX_INPUT: usize = 20_000;

/// Whether `cmd.open` is about a web page and not about a file.
pub(crate) fn is_page(path: &str) -> bool {
    path.starts_with("https://") || path.starts_with("http://")
}

/// An app can only tell what it says in `tells`, because nobody could wait for anything else.
pub(crate) fn check_told(
    tells: &Tells,
    event: &str,
    fields: &BTreeMap<String, Value>,
) -> Result<(), OsError> {
    let Some(known) = tells.get(event) else {
        return Err(OsError::Invalid(format!("`{event}` is not in `app.tells`")));
    };
    match fields.keys().find(|name| !known.contains_key(*name)) {
        Some(name) => Err(OsError::Invalid(format!("`app.tells.{event}` has no field `{name}`"))),
        None => Ok(()),
    }
}

impl Runtime {
    pub(crate) fn pass_on(&mut self, request: &Request) -> Result<Outcome, OsError> {
        let window_id = &request.window_id;
        match request.command.clone() {
            Command::Send { window_id: target, msg_type, mut payload } => {
                let target = target.unwrap_or_else(|| window_id.clone());
                self.check_target(&target, &msg_type)?;
                self.mark_target(request, &target, &msg_type, &mut payload);
                let message = Message::new(request.acting_as(), target, msg_type, payload);
                let from_timer = request.step.as_ref().is_some_and(|step| step.from_timer);
                let action = Cause::Action(request.run().map(String::from));
                self.enqueue(message, if from_timer { Cause::Timer } else { action });
            }
            Command::OpenPath { path, line } => {
                let from_timer = request.step.as_ref().is_some_and(|step| step.from_timer);
                let is_wanted =
                    is_from_person(&request.actor) || request.is_for_person() == Some(true);
                // Nobody wants windows that come by themselves.
                if from_timer || !is_wanted {
                    let text = "an app can open a file or a page only after somebody clicked";
                    return Err(OsError::Denied(text.into()));
                }
                let action = Cause::Action(request.run().map(String::from));
                if is_page(&path) {
                    // As itself too, so the person sees the address and says yes before anything leaves.
                    let message = json!({ "msg_type": "address", "payload": { "value": path, "submit": true } });
                    let open = json!({ "app": BROWSER_ID, "message": message });
                    self.enqueue(
                        Message::new(request.acting_as(), DESKTOP_ID, "os.open", open),
                        action,
                    );
                    return Ok(Outcome::default());
                }
                let place = Message::new(
                    request.acting_as(),
                    DESKTOP_ID,
                    "os.open",
                    json!({ "path": path, "line": line }),
                );
                // The app opens it as itself, so what the other app then reads passes the gate too.
                let payload = self.opening(&place)?;
                self.enqueue(Message { payload, ..place }, action);
            }
            Command::Schedule { delay_ms, msg_type, mut payload } => {
                self.check_target(window_id, &msg_type)?;
                if self.store.timers_of(window_id)?.len() >= MAX_TIMERS {
                    let text = format!("`{window_id}` waits for {MAX_TIMERS} timers already");
                    return Err(OsError::Invalid(text));
                }
                let due_ms = (self.clock)().saturating_add(delay_ms);
                self.mark_target(request, window_id, &msg_type, &mut payload);
                let message =
                    Message::new(request.acting_as(), window_id.clone(), msg_type, payload);
                self.add_timer(due_ms, &message)?;
            }
            Command::AskAgent { prompt, input } => {
                let window_id = window_id.clone();
                // An app that goes on by itself, after a timer or a result, waits for no one.
                let from_timer = request.step.as_ref().is_some_and(|step| step.from_timer);
                let background = from_timer || !is_from_person(&request.actor);
                let by_person = !from_timer && request.is_for_person() == Some(true);
                let input = input.map(|input| cut_middle(&input, MAX_INPUT));
                let mut foreign = self.foreign_for_agent(request);
                // The agent may read more than whoever asks it here, so it has to know that these are
                // not the person's words.
                let asker = self.asker(request);
                let for_guest = matches!(asker, Some(Source::Guest { .. }));
                add_all(&mut foreign, asker.into_iter().collect());
                foreign.extend(input.as_deref().map(Source::input));
                let prompt = AgentPrompt {
                    window_id,
                    prompt,
                    input,
                    background,
                    by_person,
                    for_guest,
                    foreign,
                    ..AgentPrompt::default()
                };
                self.ask_agent(prompt, true)?;
            }
            Command::Notify { title, text } => self.notify(window_id, &title, &text)?,
            Command::Tell { event, fields } => {
                let tells = self.app(window_id).map(|app| app.tells()).unwrap_or_default();
                check_told(&tells, &event, &fields)?;
                let window = self.windows.get(window_id).filter(|it| it.trial.is_none());
                if let Some(app) = window.map(|window| window.app_id.clone()) {
                    self.hear(&app, &event, &fields);
                }
            }
            Command::ReportError { error } => self.set_error(window_id, Some(error)),
            _ => {}
        }
        Ok(Outcome::default())
    }

    fn check_target(&self, window_id: &str, msg_type: &str) -> Result<(), OsError> {
        if msg_type.starts_with("os.") || self.app(window_id).is_some() {
            return Ok(());
        }
        Err(OsError::UnknownWindow(window_id.into()))
    }
}
