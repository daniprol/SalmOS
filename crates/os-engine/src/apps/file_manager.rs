//! Files: the workspace as a table with its folders at the side. A wide window also shows what is
//! in the selected text file.
//!
//! The app never touches a file itself. It asks for a listing, and shows it when `dir_listed`
//! arrives. The OS sends `files_changed` whenever anybody changes a file, so the table is
//! always up to date.

use os_core::{App, AppState, Capability, Command, IconName, Message, OsError, TextStyle, UiNode};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::widgets::{dim, icon_list, input, page, scroll, send, shorten, split, text};
use super::{FILES_ID, patches_only};
use crate::lua::LuaHooks;

const ROOT: &str = ".";
/// What the person calls it.
const HOME: &str = "Home";
const MAX_PREVIEW: usize = 2000;
/// The OS does not read larger files.
const MAX_FILE_BYTES: u64 = 1024 * 1024;
/// Endings of files that are safe to show as text.
const TEXT_ENDINGS: [&str; 24] = [
    "txt", "md", "csv", "tsv", "json", "jsonl", "lua", "rs", "py", "js", "ts", "sh", "c", "h",
    "html", "css", "xml", "svg", "toml", "yaml", "yml", "ini", "conf", "log",
];

const PICTURE_ENDINGS: [&str; 7] = ["png", "jpg", "jpeg", "gif", "webp", "bmp", "svg"];
const MONTHS: [&str; 12] =
    ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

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
}

#[derive(Clone, Serialize, Deserialize)]
struct Entry {
    name: String,
    is_dir: bool,
    size: u64,
    /// Such as `2026-12-25 19:30`.
    #[serde(default)]
    changed: String,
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
        }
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
            "place",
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
            (self.model.folder, self.model.wanted) = (folder.into(), folder.into());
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
            "files_changed" if self.wanted == ROOT => return vec![list(ROOT)],
            // The top is for the folders at the side.
            "files_changed" => return vec![list(ROOT), list(&self.wanted)],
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

    fn go(&mut self, folder: String) -> Vec<Command> {
        self.wanted = folder;
        vec![list(&self.wanted)]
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

    fn open(&mut self) -> Vec<Command> {
        let Some(entry) = self.selected_entry() else { return Vec::new() };
        let path = self.path_of(&entry.name);
        if entry.is_dir {
            return self.go(path);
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
            Some(preview) => split(0.6, self.table(), preview),
            None => self.table(),
        };
        let title = self.folder.rsplit('/').next().filter(|name| *name != ROOT);
        let content = split(0.27, self.places(), content);
        page(title.unwrap_or("Files"), 660, 400, vec![self.toolbar(), content, dim(self.status())])
    }

    fn toolbar(&self) -> UiNode {
        let children = if let Some(name) = &self.new_name {
            // Enter creates the file.
            vec![
                input("name", name, "Name of the new file"),
                UiNode::icon_button("cancel", IconName::Close, "Cancel", true),
            ]
        } else {
            let folders = self.folder.split('/').filter(|name| *name != ROOT);
            let path: Vec<&str> = [HOME].into_iter().chain(folders).collect();
            vec![
                UiNode::icon_button("up", IconName::Up, "Up", self.folder != ROOT),
                text(path.join("  /  "), TextStyle::Normal),
                UiNode::icon_button("new_file", IconName::Plus, "New file", true),
                UiNode::icon_button("delete", IconName::Trash, "Delete", self.selected.is_some()),
            ]
        };
        UiNode::Row { gap: None, children }
    }

    fn places(&self) -> UiNode {
        let top = self.folder.split('/').next();
        let selected = match top {
            Some(ROOT) => Some(0),
            top => {
                self.places.iter().position(|place| Some(place.as_str()) == top).map(|it| it + 1)
            }
        };
        let folders = self.places.iter().map(|place| (IconName::Folder, place.clone()));
        icon_list("place", [(IconName::Home, HOME.into())].into_iter().chain(folders), selected)
    }

    /// The line at the bottom.
    fn status(&self) -> String {
        if let Some(name) = self.new_name.as_deref().map(str::trim) {
            return self.problem_with(name).unwrap_or("Enter creates the file").into();
        }
        let count = match self.entries.len() {
            1 => "1 item".into(),
            count => format!("{count} items"),
        };
        match &self.selected {
            Some(name) => format!("{count}, {name} selected"),
            None => count,
        }
    }

    fn table(&self) -> UiNode {
        let selected = self.selected.as_deref();
        let row = |entry: &Entry| vec![entry.name.clone(), changed_text(entry), size_text(entry)];
        UiNode::Table {
            id: "pick".into(),
            headers: ["Name", "Changed", "Size"].map(String::from).to_vec(),
            rows: self.entries.iter().map(row).collect(),
            icons: self.entries.iter().map(icon_of).collect(),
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
    !entry.is_dir
        && entry.size <= MAX_FILE_BYTES
        && ending_of(entry).is_none_or(|ending| TEXT_ENDINGS.contains(&ending.as_str()))
}

fn ending_of(entry: &Entry) -> Option<String> {
    entry.name.rsplit_once('.').map(|(_, ending)| ending.to_lowercase())
}

fn icon_of(entry: &Entry) -> IconName {
    let is_picture = |ending: String| PICTURE_ENDINGS.contains(&ending.as_str());
    match entry {
        Entry { is_dir: true, .. } => IconName::Folder,
        _ if ending_of(entry).is_some_and(is_picture) => IconName::Picture,
        _ => IconName::File,
    }
}

/// `2026-12-25 19:30` becomes `25 Dec 2026, 19:30`.
fn changed_text(entry: &Entry) -> String {
    let parts: Vec<&str> = entry.changed.split([' ', '-']).collect();
    let [year, month, day, time] = parts[..] else { return String::new() };
    let month = month.parse::<usize>().ok().and_then(|month| MONTHS.get(month.checked_sub(1)?));
    let day = day.trim_start_matches('0');
    month.map_or(String::new(), |month| format!("{day} {month} {year}, {time}"))
}

fn size_text(entry: &Entry) -> String {
    match entry.size {
        _ if entry.is_dir => String::new(),
        size @ 0..1024 => format!("{size} B"),
        size if size < 1024 * 1024 => format!("{} KB", size.div_ceil(1024)),
        size => format!("{} MB", size.div_ceil(1024 * 1024)),
    }
}
