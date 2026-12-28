//! What the OS remembers so that it can go back in time and survive a crash.

use serde::{Deserialize, Serialize};

use crate::agent::{ToolCall, ToolResult};
use crate::app::AppState;
use crate::document::Step;
use crate::event::{Actor, Message};

/// One undoable step. It holds both sides, so it works in either direction.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Change {
    /// The event that caused it.
    pub seq: u64,
    pub at_ms: u64,
    /// Who did it.
    pub actor: Actor,
    pub window_id: String,
    /// What a person reads in the history, such as `Notes: typed in body`.
    pub label: String,
    /// What the agent did it for, such as `because of the request “Sort my notes”`.
    #[serde(default)]
    pub why: Option<String>,
    /// The id of the [`crate::Run`] that led to it.
    #[serde(default)]
    pub run: Option<String>,
    pub kind: ChangeKind,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ChangeKind {
    /// An app's model or code changed.
    App { before: AppState, after: AppState },
    /// A text file was written. `before` is `None` when it didn't exist. `made_folder` is the
    /// outermost folder that had to be made for it.
    FileWritten {
        path: String,
        before: Option<String>,
        after: String,
        #[serde(default)]
        made_folder: Option<String>,
    },
    /// Some lines of a text file changed, while it was open or because an agent worked in it.
    /// `file` is a number for the bytes that its lines came from, when it is no text: the letters for pictures
    /// mean something only there.
    Edited {
        path: String,
        steps: Vec<Step>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        file: Option<u64>,
    },
    /// A file or folder was moved to the trash.
    FileTrashed { path: String, trash_path: String },
    /// A file or folder got another path.
    FileRenamed { path: String, new_path: String },
    /// A folder was made, or something was copied to `path`. While this is undone, `kept` is where it is
    /// in the trash.
    PathMade {
        path: String,
        #[serde(default)]
        kept: Option<String>,
    },
    /// A shell command changed files. `missed` are those that were too large for a copy. The folders
    /// are those that it made and removed. All are empty when there was no way to make copies.
    FilesChanged {
        files: Vec<FileSwap>,
        missed: Vec<String>,
        made_folders: Vec<String>,
        gone_folders: Vec<String>,
    },
    /// A window was closed, with everything in it and the timers that it was waiting for.
    WindowClosed { window: SavedWindow, timers: Vec<Timer> },
    /// An agent opened a window. While this is undone, it holds the window as it was at the end.
    WindowOpened { window: SavedWindow, timers: Vec<Timer> },
    /// An agent moved, resized, hid or showed a window.
    WindowPlaced { before: Place, after: Place },
    /// An agent chose another theme.
    ThemeChanged { before: String, after: String },
    /// The person saved, tagged, imported or removed an app in the drawer. These are the texts of
    /// its file, or `None` while there is none.
    DrawerChanged { app: String, before: Option<String>, after: Option<String> },
    /// The person decided which changes of an agent an installed app opens with. These are the patches before and
    /// after that, and none stands for the original app.
    ChangesKept { app: String, before: Vec<String>, after: Vec<String> },
    /// The person added, changed or removed a skill. These are all of its files in one text, or `None` while there
    /// is no such skill.
    SkillChanged { skill: String, before: Option<String>, after: Option<String> },
    /// The person took away a server that they had added, see [`crate::Servers`].
    ServerRemoved { server: String },
    /// The person took back what a run of an agent did, while later changes stayed. Going forward
    /// over it applies `change` backward, and the other way round. `ago` is how many places earlier
    /// in the history that change is.
    Reverted { change: Box<ChangeKind>, ago: usize },
}

/// A file before and after a command. `None` when it did not exist.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FileSwap {
    pub path: String,
    pub before: Option<FileVersion>,
    pub after: Option<FileVersion>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FileVersion {
    pub size: u64,
    /// In nanoseconds since 1970. Together with the size it tells whether a file is still the same.
    pub modified: u64,
    /// A number for the content. It tells the same about a file that undo or redo has written again,
    /// which gets a new time. `None` in older histories, and when the file could not be read.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub content: Option<u64>,
    /// The place in the trash where the file is while this version is not in use.
    pub kept: String,
}

/// All that it takes to open a window again exactly as it was.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SavedWindow {
    pub id: String,
    /// The app's name in the registry, or the name an agent gave it.
    pub app_id: String,
    /// The code of an app that an agent wrote. Such an app is not in the registry.
    pub source: Option<String>,
    /// The app whose memory this window keeps, see [`crate::App::remembers`].
    #[serde(default)]
    pub memory: Option<String>,
    /// Set when the window is only another view of the app in another window.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub view_of: Option<ViewOf>,
    #[serde(flatten)]
    pub place: Place,
    pub error: Option<String>,
    pub state: AppState,
}

/// A second window on the same live app. It has the model of the main window, and can draw it differently.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ViewOf {
    /// The id of the main window.
    pub window: String,
    /// One of [`crate::App::views`]. `None` for the view of the main window.
    pub name: Option<String>,
    /// The patches that it has from the main window. Any more are its own.
    pub patches: Vec<String>,
}

/// Where a window is on the desktop.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Place {
    pub rect: Rect,
    /// Where the window goes back to. Only set while it fills the desktop, or half of it.
    pub unzoomed: Option<Rect>,
    /// The half that it fills. `None` for all of it.
    #[serde(default)]
    pub side: Option<Side>,
    pub minimized: bool,
    /// Somebody chose the size. Until then, the window grows with its content.
    #[serde(default)]
    pub resized: bool,
}

/// One half of the desktop.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Side {
    Left,
    Right,
}

/// The place and size of a window, in logical pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

/// One tool call of an agent. It is stored before it runs with no `result`, and again after.
/// A step that has no result at startup was interrupted, and must not simply run again.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct JournalStep {
    pub task_id: String,
    pub step: u32,
    pub call: ToolCall,
    pub result: Option<ToolResult>,
}

/// A message to deliver later. It keeps the actor that asked for it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Timer {
    pub id: u64,
    pub due_ms: u64,
    pub message: Message,
}
