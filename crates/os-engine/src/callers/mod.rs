//! Agents that run outside of SalmOS, such as a Claude Code in a terminal, and use windows from there. See
//! [`os_core::Door`].
//!
//! For the harness, what such an agent does is a [`os_core::Run`] like any other: its calls are the usual tool calls, with
//! the same gate, history and Undo. What is different is here:
//!
//! - Its model runs elsewhere. So its run has no [`os_core::Brain`], and waits for the next call instead, see [`turns`].
//! - It gets only the windows that the person chose, and few tools, see [`access`].
//! - SalmOS never knows what else it has read. So its run always counts as one that has read the words of somebody else.
//! - It is the person's program and not ours, so nothing confines it. The rules here help against mistakes, and against
//!   somebody who tricks the agent. They can't stop a program that wants to do harm with the rights of the person.

mod access;
#[cfg(test)]
mod tests;
mod turns;

pub(crate) use access::scope_of;

use std::collections::VecDeque;
use std::sync::Arc;

use os_core::{
    AnswerCaller, Caller, CallerNews, Door, OsError, Outside, Scope, ToolCall, ToolResult, tr_with,
};

use crate::jobs::JobResult;
use crate::question::visible;
use crate::runtime::Runtime;

/// The start of the id of its conversation. The id of a caller follows.
const CALLER: &str = "caller:";
/// How many can be connected at the same time. Each one can ask the person something.
const MAX_CALLERS: usize = 8;
/// How many calls of one can wait for their turn.
const MAX_IN_LINE: usize = 32;
const MAX_NAME: usize = 40;
const OVER: &str = "the person did not let you in, or ended it. Don't try again by yourself. If they want it after all, \
                    they have to connect you to SalmOS again";

/// The way in, and who came through it.
#[derive(Default)]
pub(crate) struct Callers {
    door: Option<Door>,
    /// The door is open as long as this is here.
    open: Option<Box<dyn Send>>,
    problem: String,
    all: Vec<Calling>,
}

/// An agent outside, as long as it is connected.
struct Calling {
    /// Of its connection.
    number: u64,
    id: String,
    name: String,
    access: Access,
    /// What it wants next, oldest first.
    calls: VecDeque<(ToolCall, AnswerCaller)>,
    /// Gets the result of the call that runs now.
    answer: Option<AnswerCaller>,
    /// When it called last.
    called_ms: u64,
}

#[derive(Debug, Clone, PartialEq)]
enum Access {
    /// It has asked, and the person has not answered yet.
    Asked,
    Has(Scope),
    Over,
}

/// The id of the caller that a conversation is with.
pub(crate) fn caller_of(conversation: &str) -> Option<&str> {
    conversation.strip_prefix(CALLER)
}

impl Callers {
    pub fn new(door: Option<Door>) -> Self {
        Callers { door, ..Callers::default() }
    }

    fn with_id(&mut self, id: &str) -> Option<&mut Calling> {
        self.all.iter_mut().find(|caller| caller.id == id)
    }
}

impl Calling {
    fn end(&mut self) {
        self.access = Access::Over;
        self.calls.clear();
        self.answer = None;
    }
}

impl Runtime {
    /// Opens or closes the door as the settings say.
    pub(crate) fn follow_door(&mut self) {
        let is_wanted = self.settings.outside;
        if is_wanted == self.callers.open.is_some() {
            return;
        }
        self.version += 1;
        self.callers.problem.clear();
        if !is_wanted {
            self.callers.open = None;
            for caller in std::mem::take(&mut self.callers.all) {
                self.stop_caller(&caller.id);
            }
            return;
        }
        let Some(door) = &self.callers.door else { return };
        let report = self.jobs.reporter();
        match (door.open)(Arc::new(move |news| report(JobResult::Caller(news)))) {
            Ok(open) => self.callers.open = Some(open),
            Err(error) => self.callers.problem = error.to_string(),
        }
    }

    pub(crate) fn hear_caller(&mut self, news: CallerNews) {
        // It was still on its way when the person closed the door.
        if self.callers.open.is_none() {
            return;
        }
        match news {
            CallerNews::Called { caller, name, call, answer } => {
                if let Err((problem, answer)) = self.take_call(caller, &name, *call, answer) {
                    answer(ToolResult::error(problem));
                }
            }
            CallerNews::Left { caller } => {
                let index = self.callers.all.iter().position(|it| it.number == caller);
                let Some(index) = index else { return };
                let id = self.callers.all[index].id.clone();
                self.finish_visit(&id);
                self.callers.all.retain(|it| it.id != id);
                self.version += 1;
            }
        }
    }

    /// Puts a call in line. The first one of a caller asks the person first.
    fn take_call(
        &mut self,
        number: u64,
        name: &str,
        call: ToolCall,
        answer: AnswerCaller,
    ) -> Result<(), (&'static str, AnswerCaller)> {
        let now = (self.clock)();
        let known = self.callers.all.iter().position(|caller| caller.number == number);
        let index = match known {
            Some(index) => index,
            None if self.callers.all.len() >= MAX_CALLERS => {
                return Err(("too many agents use SalmOS now", answer));
            }
            // Otherwise one program could fill the screen with questions.
            None if self.callers.all.iter().any(|caller| caller.access == Access::Asked) => {
                let busy = "another agent waits for the person's answer. Try again later";
                return Err((busy, answer));
            }
            None => {
                let id = format!("{now}-{}", self.next_id());
                self.callers.all.push(Calling {
                    number,
                    id,
                    name: name_for_people(name),
                    access: Access::Asked,
                    calls: VecDeque::new(),
                    answer: None,
                    called_ms: now,
                });
                self.version += 1;
                self.callers.all.len() - 1
            }
        };
        let caller = &mut self.callers.all[index];
        if caller.access == Access::Over {
            return Err((OVER, answer));
        }
        if caller.calls.len() >= MAX_IN_LINE {
            return Err(("too many calls at the same time", answer));
        }
        caller.called_ms = now;
        caller.calls.push_back((call, answer));
        let id = caller.id.clone();
        self.go_on_for_caller(&id);
        Ok(())
    }

    /// `os.end_caller`: the person takes the windows away again.
    pub(crate) fn end_caller(&mut self, id: &str) -> Result<(), OsError> {
        let caller = self.callers.with_id(id);
        let caller =
            caller.ok_or_else(|| OsError::Invalid(format!("there is no caller `{id}`")))?;
        caller.end();
        self.stop_caller(id);
        self.version += 1;
        Ok(())
    }

    /// The window or workspace is gone. Another one can get its id, and nobody was let in to that.
    pub(crate) fn end_callers_of(&mut self, place: &str) {
        let is_there = |caller: &&Calling| match &caller.access {
            Access::Has(Scope::Window { id } | Scope::Space { id }) => id == place,
            _ => false,
        };
        let ids = self.callers.all.iter().filter(is_there).map(|caller| caller.id.clone());
        for id in ids.collect::<Vec<_>>() {
            // It is there, because nothing else changes the list meanwhile.
            let _ = self.end_caller(&id);
        }
    }

    /// For the settings.
    pub(crate) fn outside(&self) -> Option<Outside> {
        let door = self.callers.door.as_ref()?;
        let caller = |it: &Calling| {
            let scope = match &it.access {
                Access::Has(scope) => Some(scope.clone()),
                Access::Asked | Access::Over => None,
            };
            Caller {
                id: it.id.clone(),
                name: it.name.clone(),
                place: scope.as_ref().map(|it| self.title_of_part(it)).unwrap_or_default(),
                scope,
                is_over: it.access == Access::Over,
            }
        };
        Some(Outside {
            ways: door.ways.clone(),
            problem: self.callers.problem.clone(),
            callers: self.callers.all.iter().map(caller).collect(),
        })
    }
}

/// One short line. The program chose it, and it stands in questions for the person.
fn name_for_people(name: &str) -> String {
    let line = visible(name).split_whitespace().collect::<Vec<_>>().join(" ");
    let short: String = line.chars().take(MAX_NAME).collect();
    if short.is_empty() { os_core::tr("An agent").into() } else { short }
}

/// What the person sees as the request, because nobody knows what they asked for in the other program.
fn request_of(name: &str) -> String {
    tr_with("{name}, from outside of SalmOS", &[("name", &name)])
}
