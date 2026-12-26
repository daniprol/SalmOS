//! Files: the workspace as a table with its folders at the side. A wide window also shows what is
//! in the selected text file.
//!
//! The app never touches a file itself. It asks for a listing, and shows it when `dir_listed`
//! arrives. The OS sends `files_changed` whenever anybody changes a file, so the table is
//! always up to date.

use os_core::{App, AppState, Capability, Command, Message, OsError, UiNode, to_translate, tr};
use serde::Serialize;
use serde_json::{Value, json};

use super::widgets::{send, shorten};
use super::{FILES_ID, patches_only};
use crate::apps::file_kinds::opens_path;
use crate::lua::LuaHooks;
pub use entry::Entry;
use finding::Finding;

mod entry;
mod finding;
mod view;

const ROOT: &str = ".";
/// What the person calls it.
const HOME: &str = to_translate("Home");
const MAX_PREVIEW: usize = 2000;
#[derive(Default)]
pub struct FileManager {
    model: Model,
    hooks: LuaHooks,
}

#[derive(Serialize)]
struct Model {
    /// The folder in the table, relative to the workspace. `.` is the workspace itself.
    folder: String,
    /// The folder that was asked for last. It opens when its listing arrives.
    wanted: String,
    /// The folders at the side: those at the top of the workspace.
    places: Vec<String>,
    entries: Vec<Entry>,
    /// The name of the selected entry.
    selected: Option<String>,
    /// The start of the selected file, once it was read.
    preview: Option<String>,
    /// The name being typed for a new file.
    new_name: Option<String>,
    /// The entry to select when the listing arrives.
    #[serde(skip)]
    to_select: Option<String>,
    /// While the person searches, this is shown instead of the folder.
    finding: Option<Finding>,
}

impl Default for Model {
    fn default() -> Self {
        Model {
            folder: ROOT.into(),
            wanted: ROOT.into(),
            places: Vec::new(),
            entries: Vec::new(),
            selected: None,
            preview: None,
            new_name: None,
            to_select: None,
            finding: None,
        }
    }
}

impl App for FileManager {
    fn id(&self) -> &str {
        FILES_ID
    }

    fn title(&self) -> &str {
        tr("Files")
    }

    fn state_json(&self) -> Value {
        json!(self.model)
    }

    fn available_messages(&self) -> Vec<String> {
        let names = [
            "pick",
            "place",
            "up",
            "open",
            "delete",
            "new_file",
            "name",
            "create",
            "cancel",
            "show",
            "search",
            "find",
            "hit",
            "files_changed",
        ];
        self.hooks.messages(&names, &self.view())
    }

    fn update(&mut self, msg: Message) -> Vec<Command> {
        let replaced = self.hooks.update(&self.state_json(), &msg);
        replaced.unwrap_or_else(|| self.model.update(&msg))
    }

    fn view(&self) -> UiNode {
        self.hooks.view(&self.state_json(), self.model.view())
    }

    fn apply_lua_patch(&mut self, lua_code: &str) -> Result<(), OsError> {
        self.hooks.apply(lua_code, &self.state_json(), &self.model.view())
    }

    fn snapshot(&self) -> AppState {
        patches_only(&self.hooks)
    }

    /// A new start brings back the folder. The rest follows from `files_changed`.
    fn restore(&mut self, state: &AppState) -> Result<(), OsError> {
        if let Some(folder) = state.model["folder"].as_str() {
            (self.model.folder, self.model.wanted) = (folder.into(), folder.into());
        }
        self.hooks.restore(&state.patches)
    }

    /// `Desktop` is for opening a file in Notes or the Viewer.
    fn capabilities(&self) -> Vec<Capability> {
        vec![Capability::FsRead, Capability::FsWrite, Capability::FsDelete, Capability::Desktop]
    }
}

impl Model {
    fn update(&mut self, msg: &Message) -> Vec<Command> {
        if let Some(commands) = self.update_search(msg) {
            return commands;
        }
        match msg.msg_type.as_str() {
            "show" => {
                let is_dir = msg.payload["is_dir"] == true;
                return msg.text("path").map(|path| self.show(path, is_dir)).unwrap_or_default();
            }
            "files_changed" => return self.list_again(),
            "dir_listed" => return self.show_listing(msg),
            "up" => return self.go(parent(&self.folder).into()),
            "place" => {
                let index = msg.index("index").unwrap_or(0);
                let place = index.checked_sub(1).and_then(|index| self.places.get(index));
                return self.go(place.map_or(ROOT.into(), String::clone));
            }
            "pick" => {
                let entry = msg.index("index").and_then(|index| self.entries.get(index));
                let name = entry.map(|entry| entry.name.clone());
                if name != self.selected {
                    (self.selected, self.preview) = (name, None);
                }
                let is_double_click = msg.payload.get("open").is_some();
                return if is_double_click { self.open() } else { self.read_selected() };
            }
            "open" => return self.open(),
            "delete" => {
                let path = self.selected.as_deref().map(|name| self.path_of(name));
                return path.map(|path| Command::DeletePath { path }).into_iter().collect();
            }
            "file_read" => {
                let selected = self.selected.as_deref().map(|name| self.path_of(name));
                if selected.as_deref() == msg.text("path") {
                    self.preview = msg.text("content").map(|text| shorten(text, MAX_PREVIEW));
                }
            }

            "new_file" => self.new_name = Some(String::new()),
            "cancel" => self.new_name = None,
            "name" => {
                self.new_name = msg.text("value").map(String::from);
                if msg.payload.get("submit").is_some() {
                    return self.create();
                }
            }
            "create" => {
                if let Some(name) = msg.text("value") {
                    self.new_name = Some(name.into());
                }
                return self.create();
            }
            "file_written" => {
                if let Some(name) = self.new_name.take() {
                    (self.selected, self.preview) = (Some(name.trim().into()), None);
                }
            }

            // Somebody deleted the folder that is open here, so start again at the top.
            "effect_failed" if msg.text("cmd") == Some("list_dir") && self.wanted != ROOT => {
                return self.go(ROOT.into());
            }
            _ => {}
        }
        Vec::new()
    }

    fn list_again(&self) -> Vec<Command> {
        // The top is for the folders at the side.
        let folders = [ROOT, &self.wanted];
        folders[..if self.wanted == ROOT { 1 } else { 2 }].iter().map(|path| list(path)).collect()
    }

    fn go(&mut self, folder: String) -> Vec<Command> {
        (self.wanted, self.to_select) = (folder, None);
        vec![list(&self.wanted)]
    }

    /// Opens a folder, or the folder of a file with the file selected.
    fn show(&mut self, path: &str, is_dir: bool) -> Vec<Command> {
        self.finding = None;
        if is_dir {
            return self.go(path.into());
        }
        let commands = self.go(parent(path).into());
        self.to_select = path.rsplit('/').next().map(String::from);
        commands
    }

    /// Keeps the selection as long as the file exists, and reads it again because it may be
    /// what changed.
    fn show_listing(&mut self, msg: &Message) -> Vec<Command> {
        let entries = msg.payload.get("entries").cloned().unwrap_or_default();
        let entries: Vec<Entry> = serde_json::from_value(entries).unwrap_or_default();
        let folder = msg.text("path").unwrap_or(ROOT);
        if folder == ROOT {
            let folders = entries.iter().filter(|entry| entry.is_dir);
            self.places = folders.map(|entry| entry.name.clone()).collect();
        }
        if folder != self.wanted {
            return Vec::new();
        }
        self.entries = entries;
        if folder != self.folder {
            self.folder = folder.into();
            (self.selected, self.new_name) = (None, None);
        }
        if let Some(name) = self.to_select.take() {
            (self.selected, self.preview) = (Some(name), None);
        }
        if self.selected_entry().is_none() {
            (self.selected, self.preview) = (None, None);
        }
        self.read_selected()
    }

    fn read_selected(&self) -> Vec<Command> {
        match self.selected_entry() {
            Some(entry) if entry.is_text() => {
                vec![Command::ReadFile { path: self.path_of(&entry.name) }]
            }
            _ => Vec::new(),
        }
    }

    fn open(&mut self) -> Vec<Command> {
        let Some(entry) = self.selected_entry() else { return Vec::new() };
        let path = self.path_of(&entry.name);
        if entry.is_dir {
            return self.go(path);
        }
        if !entry.is_text() && !entry.is_viewable() {
            return Vec::new();
        }
        vec![send("os.open", opens_path(&path, false))]
    }

    fn create(&self) -> Vec<Command> {
        match self.new_name.as_deref().map(str::trim) {
            Some(name) if self.problem_with(name).is_none() => {
                vec![Command::WriteFile { path: self.path_of(name), content: String::new() }]
            }
            _ => Vec::new(),
        }
    }

    /// Why a new file can't have this name.
    fn problem_with(&self, name: &str) -> Option<&'static str> {
        if name.is_empty() {
            Some(tr("Type a name, such as ideas.txt"))
        } else if name.contains('/') || name == ROOT || name == ".." {
            Some(tr("A name can't contain a slash"))
        } else if self.entries.iter().any(|entry| entry.name == name) {
            Some(tr("There is a file with this name"))
        } else {
            None
        }
    }

    fn selected_entry(&self) -> Option<&Entry> {
        let selected = self.selected.as_deref()?;
        self.entries.iter().find(|entry| entry.name == selected)
    }

    fn path_of(&self, name: &str) -> String {
        if self.folder == ROOT { name.into() } else { format!("{}/{name}", self.folder) }
    }
}

fn list(path: &str) -> Command {
    Command::ListDir { path: path.into() }
}

fn parent(folder: &str) -> &str {
    folder.rsplit_once('/').map_or(ROOT, |(parent, _)| parent)
}
