//! Tool calls in the words of people: `Reading a.txt` while it happens, `Read a.txt` afterwards.

use os_core::agent::FsOp;
use os_core::{Fill, StepKind, ToolCall, fill, to_translate, tr};

use super::cut_line;
use crate::builds::build_of;
use crate::desktop::DESKTOP_ID;
use crate::people::{agent_of, answer_of};
use crate::reviews::review_of;
use crate::runtime::Runtime;

const MAX_COMMAND: usize = 40;
/// Before what an agent changed or sent at an outside service.
const USED: &str = to_translate("Used {what}");

/// What a tool call is, for the list of steps.
pub(super) struct Words {
    pub kind: StepKind,
    /// `Reading {what}`, and `Read {what}`.
    sentences: (&'static str, &'static str),
    /// `a.txt`.
    what: String,
}

impl Words {
    fn new(kind: StepKind, doing: &'static str, did: &'static str, what: String) -> Self {
        Words { kind, sentences: (doing, did), what }
    }

    pub fn doing(&self) -> String {
        fill(self.sentences.0, &[("what", &self.what)])
    }

    pub fn did(&self) -> String {
        fill(self.sentences.1, &[("what", &self.what)])
    }
}

/// What an outside service was used for, from the label of the step that did it.
pub(super) fn what_was_used(label: &str) -> &str {
    let around = tr(USED).split_once("{what}");
    let what = around.and_then(|(before, after)| label.strip_prefix(before)?.strip_suffix(after));
    what.unwrap_or(label)
}

impl Runtime {
    pub(super) fn in_words(&self, call: &ToolCall) -> Words {
        let title = |window_id: &str| self.title_or_id(window_id);
        match call {
            ToolCall::InspectUi { window_id, .. } => {
                let window_id = window_id.as_deref().unwrap_or(DESKTOP_ID);
                Words::new(
                    StepKind::Look,
                    tr("Looking at {what}"),
                    tr("Looked at {what}"),
                    title(window_id),
                )
            }
            ToolCall::SendMessage { window_id, msg_type, payload } => match msg_type.as_str() {
                "os.open" => {
                    let app = payload["app"].as_str().unwrap_or_default();
                    let known = self.registry.infos().into_iter().find(|info| info.id == app);
                    let app = known.map_or(app.into(), |info| info.title);
                    Words::new(StepKind::Use, tr("Opening {what}"), tr("Opened {what}"), app)
                }
                "os.theme" => Words::new(
                    StepKind::Use,
                    tr("Changing the theme"),
                    tr("Changed the theme"),
                    String::new(),
                ),
                "os.close" => Words::new(
                    StepKind::Use,
                    tr("Closing {what}"),
                    tr("Closed {what}"),
                    title(window_id),
                ),
                "os.remark" => Words::new(
                    StepKind::Use,
                    tr("Leaving a note in {what}"),
                    tr("Left a note in {what}"),
                    title(window_id),
                ),
                name if name.starts_with("os.") => Words::new(
                    StepKind::Use,
                    tr("Arranging {what}"),
                    tr("Arranged {what}"),
                    title(window_id),
                ),
                _ => Words::new(
                    StepKind::Use,
                    tr("Using {what}"),
                    tr("Used {what}"),
                    title(window_id),
                ),
            },
            ToolCall::HandOver { to, .. } => Words::new(
                StepKind::Use,
                tr("Bringing entries to {what}"),
                tr("Brought entries to {what}"),
                title(to),
            ),
            ToolCall::PatchWindow { window_id, new_window: true, .. } => {
                let what = title(window_id);
                Words::new(
                    StepKind::Make,
                    tr("Making the app {what}"),
                    tr("Made the app {what}"),
                    what,
                )
            }
            ToolCall::PatchWindow { window_id, .. } => Words::new(
                StepKind::Make,
                tr("Changing {what}"),
                tr("Changed {what}"),
                title(window_id),
            ),
            ToolCall::FsOps { op, path, words, .. } => match op {
                FsOp::List => {
                    let what = if path == "." { tr("your folder") } else { path };
                    Words::new(
                        StepKind::Look,
                        tr("Looking into {what}"),
                        tr("Looked into {what}"),
                        what.into(),
                    )
                }
                FsOp::Read => Words::new(
                    StepKind::Look,
                    tr("Reading {what}"),
                    tr("Read {what}"),
                    path.clone(),
                ),
                FsOp::Look => Words::new(
                    StepKind::Look,
                    tr("Looking at {what}"),
                    tr("Looked at {what}"),
                    path.clone(),
                ),
                FsOp::Write => Words::new(
                    StepKind::File,
                    tr("Writing {what}"),
                    tr("Wrote {what}"),
                    path.clone(),
                ),
                FsOp::Edit => Words::new(
                    StepKind::File,
                    tr("Changing {what}"),
                    tr("Changed {what}"),
                    path.clone(),
                ),
                FsOp::Delete => Words::new(
                    StepKind::File,
                    tr("Deleting {what}"),
                    tr("Deleted {what}"),
                    path.clone(),
                ),
                FsOp::Move => Words::new(
                    StepKind::File,
                    tr("Moving {what}"),
                    tr("Moved {what}"),
                    path.clone(),
                ),
                FsOp::Copy => Words::new(
                    StepKind::File,
                    tr("Copying {what}"),
                    tr("Copied {what}"),
                    path.clone(),
                ),
                FsOp::Find => Words::new(
                    StepKind::Look,
                    tr("Looking for {what}"),
                    tr("Looked for {what}"),
                    cut_line(words, MAX_COMMAND),
                ),
            },
            ToolCall::RunCommand { command, .. } => {
                let what = cut_line(command, MAX_COMMAND);
                Words::new(StepKind::Command, tr("Running {what}"), tr("Ran {what}"), what)
            }
            ToolCall::ScheduleEvent { window_id, .. } => {
                let (doing, did) = (tr("Setting a timer for {what}"), tr("Set a timer for {what}"));
                Words::new(StepKind::Use, doing, did, title(window_id))
            }
            ToolCall::UseService { name, .. } => match self.links.words(name) {
                Some((what, true)) => Words::new(
                    StepKind::Look,
                    tr("Reading from {what}"),
                    tr("Read from {what}"),
                    what,
                ),
                Some((what, false)) => {
                    Words::new(StepKind::Send, tr("Using {what}"), tr(USED), what)
                }
                None => Words::new(
                    StepKind::Look,
                    tr("Looking for {what}"),
                    tr("Looked for {what}"),
                    name.clone(),
                ),
            },
            ToolCall::LetProgram { what, is_command, .. } => Words::new(
                if *is_command { StepKind::Command } else { StepKind::Use },
                "{what}",
                "{what}",
                cut_line(what, MAX_COMMAND),
            ),
            ToolCall::LetIn { .. } => Words::new(
                StepKind::Use,
                tr("Asking for windows"),
                tr("Asked for windows"),
                String::new(),
            ),
            ToolCall::FindTools { query } => Words::new(
                StepKind::Look,
                tr("Looking for {what}"),
                tr("Looked for {what}"),
                cut_line(query, MAX_COMMAND),
            ),
            ToolCall::UseSkill { name, .. } => Words::new(
                StepKind::Look,
                tr("Reading the skill {what}"),
                tr("Used the skill {what}"),
                self.title_of_skill(name),
            ),
            ToolCall::ReadPage { url, link, .. } => {
                let what = match (url, link) {
                    (Some(url), _) => cut_line(url, MAX_COMMAND),
                    (None, Some(_)) => tr("a page behind a link").into(),
                    (None, None) => tr("more of the page").into(),
                };
                Words::new(StepKind::Look, tr("Reading {what}"), tr("Read {what}"), what)
            }
            ToolCall::AskPeople { people, .. } => {
                let names = self.people_named(people).unwrap_or_default();
                let names: Vec<String> = names.iter().map(agent_of).collect();
                let doing = tr("Asking {what}");
                Words::new(StepKind::Send, doing, tr("Asked {what}"), names.join(", "))
            }
            ToolCall::StartBuild { name, .. } => Words::new(
                StepKind::Make,
                tr("Starting to build {what}"),
                tr("Started to build {what}"),
                name.clone(),
            ),
            ToolCall::ChangeLines { path, .. }
            | ToolCall::FillCells { fill: Fill { path, .. }, .. } => Words::new(
                StepKind::File,
                tr("Changing {what}"),
                tr("Changed {what}"),
                path.clone(),
            ),
            ToolCall::CheckApp {} => Words::new(
                StepKind::Use,
                tr("Testing the app"),
                tr("Tested the app"),
                String::new(),
            ),
            ToolCall::Plan { .. } => {
                Words::new(StepKind::Plan, tr("Planning"), tr("Made a plan"), String::new())
            }
            ToolCall::StartAgents { agents } => {
                let names: Vec<&str> = agents.iter().map(|helper| helper.name.trim()).collect();
                Words::new(
                    StepKind::Agents,
                    tr("Working with {what}"),
                    tr("Worked with {what}"),
                    names.join(", "),
                )
            }
            ToolCall::WorkOnCopy { attempts: 0 | 1 } => Words::new(
                StepKind::Look,
                tr("Making a copy of your files"),
                tr("Made a copy of your files"),
                String::new(),
            ),
            ToolCall::WorkOnCopy { attempts } => Words::new(
                StepKind::Agents,
                tr("Making {what} attempts"),
                tr("Made {what} attempts"),
                attempts.to_string(),
            ),
            ToolCall::WaitFor(_) => Words::new(
                StepKind::Say,
                tr("Waiting for what comes next"),
                tr("Waits for what comes next"),
                String::new(),
            ),
            ToolCall::Reply { .. } => {
                Words::new(StepKind::Say, tr("Answering"), tr("Answered"), String::new())
            }
        }
    }

    fn title_or_id(&self, window_id: &str) -> String {
        match self.title_of(window_id) {
            title if title.is_empty() && window_id == DESKTOP_ID => tr("the desktop").into(),
            title if title.is_empty() => window_id.into(),
            title => title,
        }
    }

    pub(crate) fn title_of(&self, window_id: &str) -> String {
        if let Some(build) = build_of(window_id) {
            return self.builds.get(build).map(|it| it.build.title.clone()).unwrap_or_default();
        }
        if let Some(talk) = answer_of(window_id) {
            return self.asker_of(talk).map(agent_of).unwrap_or_default();
        }
        if let Some(review) = review_of(window_id) {
            return self.title_of_review(review);
        }
        self.app(window_id).map(|app| app.title().to_string()).unwrap_or_default()
    }
}
