//! What can happen in the OS (messages) and what an app can ask the OS to do (commands).

use std::collections::BTreeMap;
use std::fmt;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::chat::ChatAction;
use crate::document::{CommentChange, Replace, Selection, Step, Style, TableChange, TakeBack};
use crate::language::Language;
use crate::mail::MailAction;
use crate::online::MarketAction;
use crate::page::PageAction;
use crate::terminal::ShellMode;

/// Who caused something. Written as `human`, `system`, `agent:<name>`, `device:<name>` or `remote:<name>`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(from = "String", into = "String")]
pub enum Actor {
    /// The person sitting at this computer.
    Human,
    /// An AI agent, by name.
    Agent(String),
    /// The same person, at another computer of their own.
    Device(String),
    /// Another person or program connected over the network.
    Remote(String),
    /// The OS itself, for example when it reports the result of a command.
    System,
}

impl Actor {
    /// Whether it is the person that this SalmOS belongs to, at any of their computers. What only counts at
    /// this one, such as a key or a setting, asks for [`Actor::Human`] instead.
    pub fn is_owner(&self) -> bool {
        matches!(self, Actor::Human | Actor::Device(_))
    }
}

impl fmt::Display for Actor {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Actor::Human => write!(f, "human"),
            Actor::System => write!(f, "system"),
            Actor::Agent(name) => write!(f, "agent:{name}"),
            Actor::Device(name) => write!(f, "device:{name}"),
            Actor::Remote(name) => write!(f, "remote:{name}"),
        }
    }
}

impl From<Actor> for String {
    fn from(actor: Actor) -> Self {
        actor.to_string()
    }
}

impl From<String> for Actor {
    /// Anything unknown counts as remote, the actor with the fewest rights.
    fn from(text: String) -> Self {
        match text.split_once(':') {
            Some(("agent", name)) => Actor::Agent(name.into()),
            Some(("device", name)) => Actor::Device(name.into()),
            Some(("remote", name)) => Actor::Remote(name.into()),
            None if text == "human" => Actor::Human,
            None if text == "system" => Actor::System,
            _ => Actor::Remote(text),
        }
    }
}

/// Something that happened, addressed to one window.
///
/// Message types that start with `os.` are handled by the OS instead of the app: see
/// `os-engine/src/desktop/mod.rs` for the list. All others go to the app's `update`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Message {
    pub actor: Actor,
    pub window_id: String,
    pub msg_type: String,
    #[serde(default)]
    pub payload: Value,
}

impl Message {
    pub fn new(
        actor: Actor,
        window_id: impl Into<String>,
        msg_type: impl Into<String>,
        payload: Value,
    ) -> Self {
        Message { actor, window_id: window_id.into(), msg_type: msg_type.into(), payload }
    }

    /// A text field of the payload.
    pub fn text(&self, key: &str) -> Option<&str> {
        self.payload.get(key)?.as_str()
    }

    /// A whole-number field of the payload.
    pub fn index(&self, key: &str) -> Option<usize> {
        self.payload.get(key)?.as_u64().map(|n| n as usize)
    }
}

/// A message as it is stored on the event bus.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EventRecord {
    /// Position on the bus. Starts at 1 and only grows.
    pub seq: u64,
    /// Milliseconds since 1970.
    pub at_ms: u64,
    pub message: Message,
}

/// What an app asks the OS to do. `update` returns these instead of doing slow or dangerous
/// work itself. Each result comes back to the same window as a message (shown after `=>`).
///
/// File paths are relative to the workspace folder and can't leave it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "cmd", rename_all = "snake_case")]
pub enum Command {
    /// Sends a message to another window, or to the same one when `window_id` is left out.
    /// `os.` messages control the desktop itself.
    Send {
        #[serde(default)]
        window_id: Option<String>,
        msg_type: String,
        #[serde(default)]
        payload: Value,
    },
    /// Asks the AI agent for help with this window. An app that understands `agent_done` gets
    /// the answer: `=> agent_done { request, reply, problem? }`
    ///
    /// `input` is what the request is about, such as the output of a command. The agent reads it
    /// as data, and not as the words of the person.
    AskAgent {
        prompt: String,
        #[serde(default)]
        input: Option<String>,
    },
    /// `=> shell_done { command, stdout, stderr, code }`. In a terminal it is different: see
    /// [`ShellMode`].
    ///
    /// `ask_first` is for an app that knows that the command is not from the person who runs it,
    /// for example because somebody else typed it. Then the person has to agree in any case.
    RunShell {
        command: String,
        #[serde(default)]
        ask_first: bool,
        /// A command that the person did not write is confined to the workspace, and has no network
        /// without this.
        #[serde(default)]
        network: bool,
        #[serde(default)]
        mode: ShellMode,
    },
    /// `=> dir_listed { path, entries: [{ name, is_dir, size, changed }] }`, where `changed` is a time such
    /// as `2026-12-25 19:30`
    ListDir { path: String },
    /// Looks in a folder and everything in it for files with these words, in the name or in one line
    /// of the text. What is hidden or named in a `.gitignore` is left out.
    ///
    /// With `every_line` it leaves out the names, and finds all lines with exactly these words.
    ///
    /// `=> files_found { path, words, found: [{ path, is_dir, line?, letter?, text }] }`
    FindFiles {
        #[serde(default = "workspace")]
        path: String,
        words: String,
        #[serde(default)]
        every_line: bool,
    },
    /// `=> file_read { path, content }`
    ReadFile {
        path: String,
        /// The first and the last line to read, from 1. Also for files that are too large to read at once.
        /// The answer then says which `lines` these are, and the `total` of the file.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        lines: Option<[usize; 2]>,
    },
    /// Lets an app in WebAssembly work on something for longer than a message may take, such as a question about a
    /// large file. Its program runs once more, on a thread of its own, with [`crate::ProgramAsk::Compute`]. There
    /// it can read any part of `files`, under the names that they have here, and nothing else.
    ///
    /// A window has one at a time. When it asks for the next one, the one before ends without an answer.
    ///
    /// `=> computed { answer }`, where the answer is whatever the program says
    Compute {
        #[serde(default)]
        files: Vec<String>,
        #[serde(default)]
        input: Value,
    },
    /// Reads a file as a picture: a photo, or a page of a PDF. Lua has no word for it, because the
    /// pixels would fill the model of an app.
    ///
    /// `=> picture_ready { path, picture, page, pages, width, height }`
    OpenPicture { path: String, page: usize },
    /// `=> file_written { path }`
    WriteFile { path: String, content: String },
    /// Opens a text of any kind for a [`crate::UiNode::Document`], for as long as the window is there. The app
    /// gets the same message again whenever the document has changed or was saved, if it lists `document` in
    /// its `messages`.
    ///
    /// `=> document { path, lines, version, saved, problem?, read_only?, refused?, selection?, style? }`, where
    /// `lines` is how many it has, `read_only` and `refused` say why it can't be changed, or not be saved as it is
    /// now, and `style` is a [`crate::document::StyleHere`] when the file can have styles. For a CSV file also
    /// `cells`, the name of what is selected, `cell { name, text?, shown? }`, the one with the keyboard, and
    /// `numbers? { count, sum, average, min, max }`. For an Excel file also `sheets`, each `{ name, hidden }`,
    /// `sheet`, the name of the one that shows, and `charts?`, those on it. In a table of a Word file, there is
    /// only `cells`, and `comment` is the id of the one at the caret
    OpenDocument { path: String },
    /// This window doesn't need a document any more. What was typed is saved first.
    CloseDocument { path: String },
    /// Opens a file or a folder in the app for it, in a window of its own, after somebody clicked. This is how one app
    /// hands something to another.
    OpenPath {
        path: String,
        /// Where to go in a text, from 1.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        line: Option<usize>,
    },
    /// Changes a document that is open in this window, all steps or none. `seen` is the version that
    /// somebody had on the screen when they did it, and only the OS sets it. With `replace`, `table`,
    /// `take_back`, `style` or `comment`, the OS makes the steps, before it asks anybody.
    ///
    /// `=> document_styled { path, selection }` after `style`, and after `table` in a Word file, with what is
    /// selected now, and `=> document_commented { path, id, selection? }` after `comment`, with the words that it is
    /// about
    EditDocument {
        path: String,
        #[serde(default)]
        steps: Vec<Step>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        replace: Option<Replace>,
        /// For the lines of a CSV or Excel file, as a table. In a Word file, for the rows and columns of the
        /// table with the caret.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        table: Vec<TableChange>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        take_back: Option<TakeBack>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        style: Option<Style>,
        /// Only for a Word file.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        comment: Option<CommentChange>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        seen: Option<u64>,
    },
    /// Looks for words in a document that is open in this window. Without a capital in them, both sizes of
    /// letters are found. With `against` it looks for what is different from that document, which is open too.
    ///
    /// `=> document_found { path, words, total, index?, selection? }`, where the last two are the next place
    /// after `from`, or the one before it with `back`. In a table a place is a cell, and in a book with `sheet`, the name
    /// of the sheet that it is in
    FindInDocument {
        path: String,
        #[serde(default)]
        words: String,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        against: String,
        #[serde(default)]
        from: Selection,
        #[serde(default)]
        back: bool,
    },
    /// Reads cells of a table that is open in this window, with the results of its formulas. `at` names them, such
    /// as `B2:C5` or `B:B`.
    ///
    /// `=> cells_read { path, at, rows: [[value]] }`, where a value is a number, a text, true or false.
    /// A day is a text, such as `2026-12-29`.
    ReadCells { path: String, at: String },
    /// What is in a document that is open in this window.
    ///
    /// `=> document_outline { path, version, words, letters, titles: [{ line, level, text }], comments }`, where
    /// `letters` are all but the spaces, and each of `comments` is `{ id, line, selection, words, done, notes: [{ id,
    /// who, when, text }] }`
    OutlineDocument { path: String },
    /// Makes a file of another kind from a document that is open in this window. The ending of `new_path` says
    /// which: `.pdf`. Never replaces anything: when the name is taken, the new file gets another one, as
    /// after [`Command::CopyPath`].
    ///
    /// `=> document_exported { path, new_path }`
    ExportDocument { path: String, new_path: String },
    /// Puts a picture into a Word file that is open in this window, in the place of what the person has selected. It
    /// is as large as it says itself, and at most as wide as the text. Those in `more` come right after it.
    ///
    /// `=> picture_inserted { path, selection }`, with what is selected now
    InsertPicture {
        path: String,
        picture: String,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        more: Vec<String>,
    },
    /// Tells whether there is a dictionary for a language, or for that of the person when it names none. With `get` it is
    /// downloaded when it isn't here. Its licence doesn't allow SalmOS to have it from the beginning, so
    /// whoever offers it says how large it is, where it comes from and which licence it has.
    ///
    /// `=> dictionary { language, name, is_here, kilobytes?, licence?, site? }`, without the last three where nobody can get
    /// any
    Dictionary {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        language: Option<Language>,
        #[serde(default)]
        get: bool,
    },
    /// `=> path_deleted { path }`
    DeletePath { path: String },
    /// Gives a file or folder another path. Never replaces anything.
    ///
    /// `=> path_renamed { path, new_path }`
    RenamePath { path: String, new_path: String },
    /// `=> folder_made { path }`
    MakeFolder { path: String },
    /// Copies a file or a folder with everything in it. Never replaces anything: when the name is taken, the
    /// copy gets another one, such as `plan (2).txt`.
    ///
    /// `=> path_copied { path, new_path }`
    CopyPath { path: String, new_path: String },
    /// What people deleted, the latest first. Lua has no word for the bin: only the app Bin uses it.
    ///
    /// `=> bin_listed { entries: [{ item, name, path, is_dir, size, deleted }] }`, where `item` is its name
    /// in the bin, `path` where it was, and `deleted` a time such as `2026-12-25 19:30`
    ListBin,
    /// Puts something from the bin back where it was. `item` is as in `ListBin`.
    ///
    /// `=> path_restored { item, path }`
    RestorePath { item: String },
    /// Deletes these for good, and nobody can bring them back.
    ///
    /// `=> bin_emptied { items }`
    EmptyBin { items: Vec<String> },
    /// Compares what a part of the history changed: texts, the code of apps and their data. `from`
    /// and `to` are positions, as in `os.travel`. With `run`, only what this run of an agent and its
    /// helpers changed. Lua has no word for it.
    ///
    /// `=> changes_read { from, to, lines }`, for a [`crate::UiNode::Diff`]
    ReadChanges {
        from: usize,
        to: usize,
        #[serde(default)]
        run: Option<String>,
    },
    /// Reads an app that an agent is making. Lua has no word for it.
    ///
    /// `=> build_read { build, version, files: [{ name, text }], lines }`, where `lines` compare the
    /// code with the app that it replaces, for a [`crate::UiNode::Diff`]
    ReadBuild { build: String },
    /// Compares a copy that an agent worked on with the files of now. Lua has no word for it.
    ///
    /// `=> branch_read { branch, files, more }`, with a [`crate::BranchFile`] for each, and `more` files that
    /// are not listed
    ReadBranch { branch: String },
    /// Puts what is different in a copy into the person's files. It keeps nothing when they changed one
    /// of these files too, unless it is in `leave` or `replace`. A folder stands for everything in it. Only
    /// `os.keep_branch` makes this command.
    KeepBranch {
        branch: String,
        /// What stays as it is.
        leave: Vec<String>,
        /// Files of the person that the ones in the copy may replace.
        replace: Vec<String>,
    },
    /// Does something with the web page of this window. Lua has no word for it: only the Browser
    /// app uses the web.
    ///
    /// `=> page_loaded { page }`, or `page_picture { picture }` for [`PageAction::Look`]
    ///
    /// `ask_first` is as in `RunShell`.
    Browse {
        action: PageAction,
        #[serde(default)]
        ask_first: bool,
    },
    /// Gets data from a website that the app lists in `sites`, over https. It only reads: nothing but the
    /// address goes there.
    ///
    /// `=> fetched { address, data | text }`, with `data` when the answer is JSON
    Fetch { address: String },
    /// Reads a package that somebody shares, from an address on GitHub such as `ana/apps/trips` or from a link.
    /// Lua has no word for it: only the app drawer uses it.
    ///
    /// `=> package_read { address, package, source }`, see [`crate::PackageReader`]
    ReadPackage { address: String },
    /// Looks for apps in Agora, or puts one there. Lua has no word for it: only the app drawer
    /// uses it. The answers are in [`MarketAction`].
    Market { action: MarketAction },
    /// Reads the newest version of a saved app from where it came from, for the drawer. A skill has the word
    /// `skill:` before its name.
    ///
    /// `=> update_read { app, package, source, lines }`, with `lines` as in [`crate::UiNode::Diff`]
    ReadUpdate { app: String },
    /// Reads a skill in a folder of this computer, or in a file such as `report.zip`, without keeping it. The path is
    /// one of the workspace, or a whole one such as `~/skills/report`. Lua has no word for it, and only the person's
    /// own hands can do it.
    ///
    /// `=> package_read { address, package, source }`, as for `ReadPackage`
    ReadFolder { path: String },
    /// Looks for skills in the places where other programs keep theirs. Lua has no word for it either.
    ///
    /// `=> skills_found { skills }`, with a [`crate::NearbySkill`] for each
    FindSkills,
    /// Reads a file of a skill that is here, for the drawer.
    ///
    /// `=> skill_read { skill, file, text }`
    ReadSkill { skill: String, file: String },
    /// Reads a theme that somebody shares, without keeping it. Lua has no word for it either.
    ///
    /// `=> theme_read { source, id, name }`, where a [`crate::UiNode::Preview`] can show this `id`, or
    /// `=> theme_read { source, problem }`
    ReadTheme { source: String },
    /// Uses a tool of an outside service, such as `github.list_issues`. An app has to name each tool that
    /// it uses in [`crate::App::services`], and the person has to switch it on.
    ///
    /// `=> service_answered { tool, arguments, answer }`
    UseService {
        tool: String,
        #[serde(default)]
        arguments: Value,
    },
    /// Does something with the person's mail. Lua has no word for it: only the Mail app uses it.
    ///
    /// `=> mail_answered { action, answer, at_ms }`, with a [`crate::MailAnswer`], or with `problem`
    Mail { action: MailAction },
    /// Connects to a chat network, or says something there. Lua has no word for it: only SalmIRC uses it.
    ///
    /// `=> chat_said { network, to, kind, lines, by_agent }` for [`ChatAction::Say`], and nothing for the
    /// others. What happens in a network comes as `news`, see [`crate::ChatNews`].
    Chat { action: ChatAction },
    /// Asks the agents of other people something, and waits for their answers. Lua has no word for it: only
    /// the agent uses it, see [`crate::people`]. `people` are handles of contacts or groups.
    AskPeople { people: Vec<String>, question: String },
    /// Answers the question of somebody else's agent, see [`crate::Talk`]. Without a text the person writes
    /// the answer. Lua has no word for it.
    AnswerPerson { talk: String, text: String, sources: Vec<String> },
    /// Lets a program of others take a step of its own, see [`crate::ToolCall::LetProgram`]. The program does it, so
    /// nothing happens here. Lua has no word for it.
    LetProgram { name: String, what: String, is_command: bool },
    /// Lets an agent from outside use windows, see [`crate::Caller`]: `window`, or with `all` the workspace `space`, and
    /// without one every window. Lua has no word for it.
    LetIn {
        caller: String,
        name: String,
        window: Option<String>,
        space: Option<String>,
        all: bool,
    },
    /// Puts a text on the person's clipboard, such as the code in a letter. Lua has no word for it: only
    /// the Mail app uses it.
    Copy { text: String },
    /// Sends a message to this window later. Survives a restart.
    Schedule {
        delay_ms: u64,
        msg_type: String,
        #[serde(default)]
        payload: Value,
    },
    /// Tells the person something while they look at something else, such as that a timer is over. The OS
    /// shows it with the name of the app, see [`crate::ui::Notice`]. A window has one at a time.
    Notify {
        title: String,
        #[serde(default)]
        text: String,
    },
    /// Something that is in [`crate::App::tells`] happened. Whoever waits for just this goes on, see [`crate::matter`].
    /// Nobody gets the fields: SalmOS only compares them with what was waited for.
    Tell {
        event: String,
        #[serde(default)]
        fields: BTreeMap<String, Value>,
    },
    /// Shows an error on the window, with a `[Fix]` button that calls the agent.
    ReportError { error: String },
}

impl Command {
    /// Whether it has words that must not be stored with the events, such as a letter that an agent
    /// wrote for the person, or something said in a chat.
    pub fn is_private(&self) -> bool {
        matches!(
            self,
            Command::UseService { .. }
                | Command::Mail { .. }
                | Command::Chat { .. }
                | Command::AskPeople { .. }
                | Command::AnswerPerson { .. }
                | Command::Copy { .. }
                | Command::Tell { .. }
        )
    }
}

/// The path of the workspace itself.
fn workspace() -> String {
    ".".into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn actors_survive_a_round_trip_as_text() {
        for actor in [
            Actor::Human,
            Actor::System,
            Actor::Agent("claude".into()),
            Actor::Device("laptop".into()),
            Actor::Remote("dani:laptop".into()),
        ] {
            assert_eq!(Actor::from(actor.to_string()), actor);
        }
    }

    #[test]
    fn unknown_actors_get_the_fewest_rights() {
        assert_eq!(Actor::from("root".to_string()), Actor::Remote("root".into()));
    }
}
