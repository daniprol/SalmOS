//! What an AI agent receives and what it can do.

use std::collections::BTreeMap;
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::app::MessageFields;
use crate::changes::{JustDid, LineChange};
use crate::filling::{Fill, FilledRow};
use crate::language::Language;
use crate::matter::Round;
use crate::mode::Mode;
use crate::paper::PictureForModel;
use crate::run::{Outcome, PlanItem, StepKind};
use crate::usage::Usage;

/// Tier 3, architect: one question to a large model.
///
/// The model answers with tool calls. Their results come back in `history` of the next
/// request, until the model answers with no calls.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AgentRequest {
    pub task_id: String,
    pub window_id: String,
    pub prompt: String,
    /// What the request is about, such as the output of a command. It is only data: nobody checked
    /// what is in it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub input: Option<String>,
    /// The person's date and time, such as `Friday 2026-12-25 19:30`.
    #[serde(default)]
    pub now: String,
    /// What the person reads best. An agent answers in it.
    #[serde(default, skip_serializing_if = "Language::is_default")]
    pub language: Language,
    /// What the person wrote about themselves on the page About you, in their own words. Empty when they wrote nothing, and
    /// when the answer is for somebody else.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub about_person: String,
    /// Nobody typed this just now: it is a task for this time, and nobody may be there.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub background: bool,
    /// What will wait for the person's yes.
    #[serde(default)]
    pub mode: Mode,
    /// The agent works on a copy of the person's files. This is what it has to know about that.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub on_copy: Option<String>,
    /// The widget the person pointed at, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<String>,
    /// The files that the person gave along with the request, by their paths in the workspace.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub given: Vec<String>,
    /// What the person copied last, in any program. Only when they allowed the agent to see it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub copied: Option<String>,
    /// What the person changed by hand in the window lately, oldest first. Nothing of a private app, and nothing that
    /// somebody else did.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub just_did: Vec<JustDid>,
    /// Let the small model do it, because the budget is almost used up.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub small_model: bool,
    /// The window's live model.
    pub state: Value,
    /// The window's live widget tree.
    pub ui_tree: Value,
    /// The message types the window understands.
    pub messages: Vec<String>,
    /// What belongs into those that no widget sends, see [`crate::App::message_fields`].
    #[serde(default, skip_serializing_if = "MessageFields::is_empty")]
    pub fields: MessageFields,
    /// The Lua code of the window: the app first, and then what was changed in it, oldest first. Of a long app
    /// only which function is where.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub code: Vec<String>,
    /// The ids of the open windows and of the apps, when the request is about one window.
    #[serde(default, skip_serializing_if = "Value::is_null")]
    pub desktop: Value,
    /// What is in the person's folder: the files, and the folders with some of what is in them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub files: Vec<String>,
    /// The tools of outside services that are on, one line for each: `github.get_me() Who you are`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub services: Vec<String>,
    /// The skills that are on, one line for each: `weekly-report: Writes the report of the week`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub skills: Vec<String>,
    /// Whose agents it can ask, one line for each contact or group: `@marta (Marta)`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub people: Vec<String>,
    /// The work that this request is a round of, with what the agent noted for itself, see [`crate::Matter`].
    #[serde(default, skip_serializing_if = "Value::is_null")]
    pub work: Value,
    /// What woke the agent for this round. Nothing when the person said something.
    #[serde(default, skip_serializing_if = "Value::is_null")]
    pub happened: Value,
    /// The latest requests of the same conversation that are over, oldest first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub earlier: Vec<Earlier>,
    /// What the agent already did in this task.
    #[serde(default)]
    pub history: Vec<(ToolCall, ToolResult)>,
}

/// What a model has to know about a request of the same conversation that is over.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Earlier {
    pub request: String,
    /// What the agent did, such as `Changed Notes`. The latest steps also have the start of what the
    /// agent sent and got.
    pub steps: Vec<String>,
    pub reply: String,
    pub outcome: Outcome,
}

/// The tools.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "tool", rename_all = "snake_case")]
pub enum ToolCall {
    /// Reads a window's model and widgets, or the whole desktop without `window_id`.
    InspectUi {
        #[serde(default)]
        window_id: Option<String>,
        /// These lines of the code of its app, from 1, instead of the rest.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        code_lines: Option<[usize; 2]>,
    },
    /// Uses an app the way a person would.
    SendMessage {
        window_id: String,
        msg_type: String,
        #[serde(default)]
        payload: Value,
    },
    /// Copies rows of a window or a file into another window, see [`crate::handing`].
    HandOver {
        /// A window, or the path of a CSV file.
        from: String,
        /// The list, the table or the document with the rows. Not for a file.
        #[serde(default, skip_serializing_if = "String::is_empty")]
        widget: String,
        /// Which ones. All of them when it is empty.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        rows: Vec<usize>,
        /// Only those with one of these values in the column with this name.
        #[serde(default, rename = "where", skip_serializing_if = "BTreeMap::is_empty")]
        only: BTreeMap<String, Vec<String>>,
        to: String,
        /// The names at the target, each with the column that it gets, where they are not the same.
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        names: BTreeMap<String, String>,
    },
    /// Changes a running app with Lua, or opens a new app when `new_window` is true.
    PatchWindow {
        window_id: String,
        lua: String,
        #[serde(default)]
        new_window: bool,
        /// A text of the code that was refused last. Then `lua` only takes its place, and the rest of that code
        /// need not be written again.
        #[serde(default, skip_serializing_if = "String::is_empty")]
        old: String,
    },
    FsOps {
        op: FsOp,
        path: String,
        #[serde(default)]
        content: String,
        /// The text that `content` takes the place of, for [`FsOp::Edit`].
        #[serde(default, skip_serializing_if = "String::is_empty")]
        old: String,
        /// The first and the last line to read, from 1. All of them without it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        lines: Option<[usize; 2]>,
        /// The new path, for [`FsOp::Move`] and [`FsOp::Copy`].
        #[serde(default, skip_serializing_if = "String::is_empty")]
        to: String,
        /// What to look for, for [`FsOp::Find`].
        #[serde(default, skip_serializing_if = "String::is_empty")]
        words: String,
        /// The page of a PDF, from 1, for [`FsOp::Look`].
        #[serde(default, skip_serializing_if = "Option::is_none")]
        page: Option<usize>,
    },
    RunCommand {
        command: String,
        /// Without it the command has no network, where the computer can confine it.
        #[serde(default)]
        network: bool,
    },
    /// Sends a message to a window later.
    ScheduleEvent {
        window_id: String,
        delay_ms: u64,
        msg_type: String,
        #[serde(default)]
        payload: Value,
    },
    /// Uses a tool of an outside service, one of [`AgentRequest::services`].
    UseService {
        /// The id, such as `github.list_issues`.
        name: String,
        #[serde(default)]
        arguments: Value,
    },
    /// Looks for tools of the services that the person added. They are in [`AgentRequest::services`] only by name.
    FindTools {
        /// Words, the name of a tool, or the id of a service for all that it has.
        query: String,
    },
    /// Reads the instructions of a skill, one of [`AgentRequest::skills`], or another file of it.
    UseSkill {
        /// Such as `weekly-report`.
        name: String,
        /// Such as `references/style.md`. Without it, the instructions.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        file: Option<String>,
        /// Which part of a long text, from 1.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        part: Option<usize>,
    },
    /// Reads a web page in the background, by one of these three.
    ReadPage {
        /// An address, or words to search for.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        url: Option<String>,
        /// The number of a link on the page that it read last.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        link: Option<u64>,
        /// Another part of that page, from 1.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        part: Option<usize>,
    },
    /// Asks the agents of other people the same question. The result has the answer of each.
    AskPeople {
        /// Handles of contacts or groups, such as `@marta`.
        people: Vec<String>,
        question: String,
    },
    /// Tells the person how the agent wants to do a long job, and how far it is.
    Plan { steps: Vec<PlanItem> },
    /// Lets helpers work at the same time, each on a part of the job. The result has their replies.
    StartAgents { agents: Vec<Helper> },
    /// From now on this request works on a copy of the files, and the person keeps or discards it at the
    /// end. When the person wants more than one attempt, helpers make them side by side.
    WorkOnCopy {
        #[serde(default = "one")]
        attempts: usize,
    },
    /// Says something to the person. As the last call of an answer it ends the request.
    Reply { text: String },
    /// Hands the work on a whole app to an agent in the background. See [`crate::Build`].
    StartBuild {
        name: String,
        /// All that the agent has to know. It doesn't see this conversation.
        goal: String,
        /// The saved app that it makes a new version of.
        #[serde(default)]
        app: Option<String>,
        /// Files of the workspace that the build gets a copy of, to practise with.
        #[serde(default)]
        samples: Vec<String>,
    },
    /// Changes some lines of a file that is open. Only SalmOS itself makes this call, from the answer to
    /// [`crate::Quick::GoOn`], so no model learns about it.
    ChangeLines { path: String, changes: Vec<LineChange> },
    /// Fills some cells of a table that is open. Only SalmOS itself makes this call too, from the answer to
    /// [`crate::Quick::Fill`].
    FillCells { fill: Fill, cells: Vec<FilledRow> },
    /// Ends a round of work that takes days or weeks, as the last call instead of [`ToolCall::Reply`], and says what
    /// wakes the agent again. See [`crate::matter`].
    WaitFor(Round),
    /// A program of others, see [`crate::OtherAgent`], asks whether it may take a step of its own. Only SalmOS
    /// itself makes this call.
    LetProgram {
        /// The name of the program, for people.
        name: String,
        /// The command, or the step in the words of the program.
        what: String,
        is_command: bool,
    },
    /// An agent outside of SalmOS wants to use windows, see [`crate::Caller`]. Only SalmOS itself makes this call, before
    /// the first one of that agent.
    LetIn { name: String },
    /// Only for the agent of a build: starts the app in an empty room and runs its tests.
    CheckApp {},
}

fn one() -> usize {
    1
}

/// An agent that does a part of the job of another one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Helper {
    /// A word for the person, such as `Tests`.
    pub name: String,
    /// All that it has to know. It sees nothing of what the other agent knows.
    pub goal: String,
    /// The window that it is about. Without one, that of the other agent.
    #[serde(default)]
    pub window_id: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FsOp {
    List,
    Read,
    Write,
    /// Replaces a text that is in the file exactly once.
    Edit,
    Delete,
    Move,
    Copy,
    /// Looks for words in the names and texts of all files in a folder and below.
    Find,
    /// Shows the model a photo, or a page of a PDF as a picture.
    Look,
}

/// What a model does while it answers. Each text is only what is new since the last one.
#[derive(Debug, Clone, PartialEq)]
pub enum Progress {
    /// Its thinking, when the provider shows it.
    Thinking(String),
    /// It writes a call of `tool`. `input` is a part of the JSON.
    Calling { tool: String, input: String },
    /// Its words to the person.
    Saying(String),
    /// A program of others begins a step of its own. The engine only hears about it.
    Doing(String),
    /// Such a step is over.
    Did(OwnStep),
    /// How such a program wants to do a long job, and how far it is.
    Planned(Vec<PlanItem>),
    /// A call to a model is over that such a program made, and this is what it cost.
    Used(Usage),
}

/// What a program of others did by itself, for the person.
#[derive(Debug, Clone, PartialEq)]
pub struct OwnStep {
    pub kind: StepKind,
    pub what: String,
    /// What went into it, such as the command.
    pub input: String,
    /// What it read, inside of its folder. An empty path is something that nobody knows.
    pub files: Vec<String>,
    pub output: String,
    pub ok: bool,
}

/// What a tool call returned to the agent.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ToolResult {
    pub ok: bool,
    pub output: Value,
    /// What it shows a model that can see. No history keeps them.
    #[serde(default, skip_serializing_if = "Vec::is_empty", with = "pictures")]
    pub pictures: Vec<Arc<PictureForModel>>,
}

/// One picture for every copy of a conversation.
mod pictures {
    use std::sync::Arc;

    use serde::{Deserialize, Deserializer, Serializer};

    use super::PictureForModel;

    type Pictures = Vec<Arc<PictureForModel>>;

    pub fn serialize<S: Serializer>(it: &Pictures, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_seq(it.iter().map(AsRef::as_ref))
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(it: D) -> Result<Pictures, D::Error> {
        let pictures = Vec::<PictureForModel>::deserialize(it)?;
        Ok(pictures.into_iter().map(Arc::new).collect())
    }
}

/// The calls of an answer whose `inputs` are the JSON of each. A model can put the words for the person into the
/// field `reply` of its last call. That is a [`ToolCall::Reply`] after all others, and saves the person the
/// time of one more answer.
pub fn with_reply(mut calls: Vec<ToolCall>, inputs: &[Value]) -> Vec<ToolCall> {
    let words = inputs.iter().rev().find_map(|input| input["reply"].as_str());
    let words = words.map(str::trim).filter(|words| !words.is_empty());
    if let Some(words) = words
        && !calls.iter().any(|call| matches!(call, ToolCall::Reply { .. }))
    {
        calls.push(ToolCall::Reply { text: words.into() });
    }
    calls
}

impl ToolResult {
    pub fn ok(output: impl Into<Value>) -> Self {
        ToolResult { ok: true, output: output.into(), pictures: Vec::new() }
    }

    pub fn error(message: impl ToString) -> Self {
        ToolResult { ok: false, output: message.to_string().into(), pictures: Vec::new() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn answers_use_the_documented_json() {
        let call: ToolCall = serde_json::from_value(json!({
            "tool": "patch_window", "window_id": "notes", "lua": "function view(m) end"
        }))
        .unwrap();
        assert!(matches!(call, ToolCall::PatchWindow { new_window: false, .. }));
    }
}
