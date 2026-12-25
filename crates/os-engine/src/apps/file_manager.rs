//! Files: the workspace as a table, with a look inside the selected text file.
//!
//! The app never touches a file itself. It asks for a listing, and shows it when `dir_listed`
//! arrives. The OS sends `files_changed` whenever anybody changes a file, so the table is
//! always up to date.

use os_core::{App, AppState, Capability, Command, IconName, Message, OsError, TextStyle, UiNode};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::widgets::{column, dim, input, page, row, scroll, send, shorten, split, text};
use super::{FILES_ID, patches_only};
use crate::lua::LuaHooks;

const ROOT: &str = ".";
const MAX_PREVIEW: usize = 2000;
/// The OS does not read larger files.
const MAX_FILE_BYTES: u64 = 1024 * 1024;
/// Endings of files that are safe to show as text.
const TEXT_ENDINGS: [&str; 24] = [
    "txt", "md", "csv", "tsv", "json", "jsonl", "lua", "rs", "py", "js", "ts", "sh", "c", "h",
    "html", "css", "xml", "svg", "toml", "yaml", "yml", "ini", "conf", "log",
];

#[derive(Default)]
pub struct FileManager {
    model: Model,
    hooks: LuaHooks,
}

#[derive(Serialize)]
struct Model {
    /// The folder in the table, relative to the workspace. `.` is the workspace itself.
    folder: String,
    entries: Vec<Entry>,
    /// The name of the selected entry.
    selected: Option<String>,
    /// The start of the selected file, once it was read.
    preview: Option<String>,
    /// The name being typed for a new file.
    new_name: Option<String>,
}

#[derive(Clone, Serialize, Deserialize)]
struct Entry {
    name: String,
    is_dir: bool,
    size: u64,
}

impl Default for Model {
    fn default() -> Self {
        let folder = ROOT.into();
        Model { folder, entries: Vec::new(), selected: None, preview: None, new_name: None }
    }
}

impl App for FileManager {
    fn id(&self) -> &str {
        FILES_ID
    }

    fn title(&self) -> &str {
        "Files"
    }

    fn state_json(&self) -> Value {
        json!(self.model)
    }

    fn available_messages(&self) -> Vec<String> {
        let names = [
            "pick",
            "up",
            "open",
            "delete",
            "new_file",
            "name",
            "create",
            "cancel",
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
            self.model.folder = folder.into();
        }
        self.hooks.restore(&state.patches)
    }

    /// `Desktop` is for opening a file in Notes.
    fn capabilities(&self) -> Vec<Capability> {
        vec![Capability::FsRead, Capability::FsWrite, Capability::FsDelete, Capability::Desktop]
    }
}

impl Model {
    fn update(&mut self, msg: &Message) -> Vec<Command> {
        match msg.msg_type.as_str() {
            "files_changed" => return vec![list(&self.folder)],
            "dir_listed" => return self.show_listing(msg),
            "up" => return vec![list(parent(&self.folder))],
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
            "effect_failed" if msg.text("cmd") == Some("list_dir") && self.folder != ROOT => {
                self.folder = ROOT.into();
                return vec![list(ROOT)];
            }
            _ => {}
        }
        Vec::new()
    }

    /// Keeps the selection as long as the file exists, and reads it again because it may be
    /// what changed.
    fn show_listing(&mut self, msg: &Message) -> Vec<Command> {
        let entries = msg.payload.get("entries").cloned().unwrap_or_default();
        self.entries = serde_json::from_value(entries).unwrap_or_default();
        let folder = msg.text("path").unwrap_or(ROOT);
        if folder != self.folder {
            self.folder = folder.into();
            (self.selected, self.new_name) = (None, None);
        }
        if self.selected_entry().is_none() {
            (self.selected, self.preview) = (None, None);
        }
        self.read_selected()
    }

    fn read_selected(&self) -> Vec<Command> {
        match self.selected_entry() {
            Some(entry) if is_text(entry) => {
                vec![Command::ReadFile { path: self.path_of(&entry.name) }]
            }
            _ => Vec::new(),
        }
    }

    fn open(&self) -> Vec<Command> {
        let Some(entry) = self.selected_entry() else { return Vec::new() };
        let path = self.path_of(&entry.name);
        if entry.is_dir {
            return vec![list(&path)];
        }
        if !is_text(entry) {
            return Vec::new();
        }
        let message = json!({ "msg_type": "open_file", "payload": { "path": path } });
        vec![send("os.open", json!({ "app": "notes", "reuse": true, "message": message }))]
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
            Some("Type a name, such as ideas.txt")
        } else if name.contains('/') || name == ROOT || name == ".." {
            Some("A name can't contain a slash")
        } else if self.entries.iter().any(|entry| entry.name == name) {
            Some("There is a file with this name")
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

    fn view(&self) -> UiNode {
        let content = match self.preview() {
            _ if self.entries.is_empty() => dim("This folder is empty"),
            Some(preview) => split(0.55, self.table(), preview),
            None => self.table(),
        };
        page("Files", 440, 260, vec![self.toolbar(), UiNode::Separator, content])
    }

    fn toolbar(&self) -> UiNode {
        if let Some(name) = &self.new_name {
            // Enter creates the file.
            let naming = row(vec![
                input("name", name, "Name of the new file"),
                UiNode::icon_button("cancel", IconName::Close, "Cancel", true),
            ]);
            let problem = self.problem_with(name.trim()).filter(|_| !name.is_empty());
            return column(std::iter::once(naming).chain(problem.map(dim)).collect());
        }
        let folder = match self.folder.as_str() {
            ROOT => "workspace".into(),
            folder => format!("workspace/{folder}"),
        };
        let children = vec![
            UiNode::icon_button("up", IconName::Up, "Up", self.folder != ROOT),
            text(folder, TextStyle::Normal),
            UiNode::icon_button("new_file", IconName::Plus, "New file", true),
            UiNode::icon_button("delete", IconName::Trash, "Delete", self.selected.is_some()),
        ];
        UiNode::Row { gap: Some(2), children }
    }

    fn table(&self) -> UiNode {
        let selected = self.selected.as_deref();
        let icon = |entry: &Entry| if entry.is_dir { IconName::Folder } else { IconName::File };
        UiNode::Table {
            id: "pick".into(),
            headers: vec!["Name".into(), "Size".into()],
            rows: self.entries.iter().map(|e| vec![e.name.clone(), size_text(e)]).collect(),
            icons: self.entries.iter().map(icon).collect(),
            selected_index: self.entries.iter().position(|e| Some(e.name.as_str()) == selected),
        }
    }

    /// The start of the selected file, when it is a text.
    fn preview(&self) -> Option<UiNode> {
        let content = self.preview.as_ref()?;
        let content = if content.is_empty() {
            dim("An empty file")
        } else {
            text(content.clone(), TextStyle::Normal)
        };
        Some(scroll("preview", vec![content]))
    }
}

fn list(path: &str) -> Command {
    Command::ListDir { path: path.into() }
}

fn parent(folder: &str) -> &str {
    folder.rsplit_once('/').map_or(ROOT, |(parent, _)| parent)
}

/// Decided by the name, because asking the OS to read a picture shows an error. A name without
/// an ending, such as `Makefile`, is usually text.
fn is_text(entry: &Entry) -> bool {
    let ending = entry.name.rsplit_once('.').map(|(_, ending)| ending.to_lowercase());
    !entry.is_dir
        && entry.size <= MAX_FILE_BYTES
        && ending.is_none_or(|ending| TEXT_ENDINGS.contains(&ending.as_str()))
}

fn size_text(entry: &Entry) -> String {
    match entry.size {
        _ if entry.is_dir => "Folder".into(),
        size @ 0..1024 => format!("{size} B"),
        size if size < 1024 * 1024 => format!("{} KB", size.div_ceil(1024)),
        size => format!("{} MB", size.div_ceil(1024 * 1024)),
    }
}
