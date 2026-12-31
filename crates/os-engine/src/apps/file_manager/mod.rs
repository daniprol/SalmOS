//! Files: the workspace as a table with its folders at the side. A wide window also shows what is
//! in the selected text file.
//!
//! The app never touches a file itself. It asks for a listing, and shows it when `dir_listed`
//! arrives. The OS sends `files_changed` whenever anybody changes a file, so the table is
//! always up to date.
//!
//! - [`choosing`]: which entries are selected.
//! - [`changing`]: cut, paste, delete and names.
//! - [`menu`]: the same by right click.
//! - [`finding`]: the search.

use os_core::{
    App, AppState, Capability, Command, CopiedFiles, Message, MessageFields, OsError, SystemInfo,
    UiNode, message_fields, to_translate, tr, tr_with,
};
use serde::Serialize;
use serde_json::{Value, json};

use super::widgets::{dismiss_error, send, shorten};
use super::{FILES_ID, patches_only};
use crate::apps::file_kinds::opens_path;
use crate::lua::LuaHooks;
use changing::{Naming, name_of};
pub use entry::{
    Entry, ROOT, day_text, folder_and_name, listed_entries, parent, size_text, within,
};
use finding::Finding;

mod changing;
mod choosing;
mod entry;
mod finding;
mod menu;
mod view;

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
    /// The names of the selected entries.
    selected: Vec<String>,
    /// The one that the person clicked last.
    cursor: Option<String>,
    /// The start of the selected file, once it was read.
    preview: Option<String>,
    /// The name that the person types.
    naming: Option<Naming>,
    /// What the person tried and Files can't do.
    problem: Option<String>,
    /// The entries to select when the listing arrives.
    #[serde(skip)]
    arrived: Vec<String>,
    /// What can be pasted. Only the person knows it.
    #[serde(skip)]
    copied: CopiedFiles,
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
            selected: Vec::new(),
            cursor: None,
            preview: None,
            naming: None,
            problem: None,
            arrived: Vec::new(),
            copied: CopiedFiles::default(),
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
            "cut",
            "copy",
            "paste",
            "rename",
            "pin",
            "new_file",
            "new_folder",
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

    fn message_fields(&self) -> MessageFields {
        let path = ("path", "a file, which is selected in its folder, or a folder to open");
        let paths = ("paths", "several files of one folder, instead of `path`");
        message_fields(&[("show", &[path, ("is_dir", "true for a folder"), paths])])
    }

    fn update(&mut self, msg: Message) -> Vec<Command> {
        if let Some(commands) = self.hooks.update(&self.state_json(), &msg) {
            return commands;
        }
        self.model.update(&msg)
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

    fn observe(&mut self, system: &SystemInfo) {
        if self.model.copied != system.copied_files {
            self.model.copied = system.copied_files.clone();
        }
    }

    /// `Desktop` is for opening a file in Notes or the Viewer, and for what is copied.
    fn capabilities(&self) -> Vec<Capability> {
        vec![Capability::FsRead, Capability::FsWrite, Capability::FsDelete, Capability::Desktop]
    }
}

impl Model {
    fn update(&mut self, msg: &Message) -> Vec<Command> {
        if let Some(commands) = self.update_search(msg) {
            return commands;
        }
        if let Some(commands) = self.update_files(msg) {
            return commands;
        }
        match msg.msg_type.as_str() {
            "show" => {
                let paths: Vec<String> =
                    serde_json::from_value(msg.payload["paths"].clone()).unwrap_or_default();
                if let Some(path) = paths.first() {
                    let commands = self.show(path, false);
                    self.arrived = paths.iter().map(|path| name_of(path).into()).collect();
                    return commands;
                }
                let is_dir = msg.payload["is_dir"] == true;
                return msg.text("path").map(|path| self.show(path, is_dir)).unwrap_or_default();
            }
            "files_changed" => return self.list_again(),
            "dir_listed" => return self.show_listing(msg),
            "up" => return self.go(parent(&self.folder).into()),
            "place" => {
                let index = msg.index("index").unwrap_or(0);
                let place = index.checked_sub(1).and_then(|index| self.places.get(index));
                let place = place.map_or(ROOT.into(), String::clone);
                if msg.text("dropped").is_some() {
                    return self.move_into(&place);
                }
                return self.go(place);
            }
            "pick" => return self.choose(msg),
            "open" => return self.open(),
            "file_read" => {
                let selected = self.only_chosen().map(|entry| self.path_of(&entry.name));
                if selected.as_deref() == msg.text("path") {
                    self.preview = msg.text("content").map(|text| shorten(text, MAX_PREVIEW));
                }
            }

            // Somebody deleted the folder that is open here, which is no mistake of the person.
            "effect_failed" if msg.text("cmd") == Some("list_dir") && self.wanted != ROOT => {
                let mut commands = self.go(parent(&self.wanted).into());
                commands.push(dismiss_error());
                return commands;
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
        (self.wanted, self.problem) = (folder, None);
        self.arrived.clear();
        vec![list(&self.wanted)]
    }

    /// Opens a folder, or the folder of a file with the file selected.
    fn show(&mut self, path: &str, is_dir: bool) -> Vec<Command> {
        self.finding = None;
        if is_dir {
            return self.go(path.into());
        }
        let commands = self.go(parent(path).into());
        self.cursor = None;
        self.arrived.extend(path.rsplit('/').next().map(String::from));
        commands
    }

    /// Reads the selected file again, because it may be what changed.
    fn show_listing(&mut self, msg: &Message) -> Vec<Command> {
        let entries = listed_entries(msg);
        let folder = msg.text("path").unwrap_or(ROOT);
        if folder == ROOT {
            let folders = entries.iter().filter(|entry| entry.is_dir);
            self.places = folders.map(|entry| entry.name.clone()).collect();
        }
        if folder != self.wanted {
            return Vec::new();
        }
        if folder != self.folder {
            self.folder = folder.into();
            (self.selected, self.cursor, self.naming) = (Vec::new(), None, None);
        }
        let selected = self.select_in(&entries);
        self.entries = entries;
        self.select(selected);
        self.read_selected()
    }

    fn read_selected(&self) -> Vec<Command> {
        match self.only_chosen() {
            Some(entry) if entry.is_text() => {
                vec![Command::ReadFile { path: self.path_of(&entry.name), lines: None }]
            }
            _ => Vec::new(),
        }
    }

    fn open(&mut self) -> Vec<Command> {
        let Some(entry) = self.only_chosen().cloned() else { return Vec::new() };
        let path = self.path_of(&entry.name);
        if entry.is_dir {
            return self.go(path);
        }
        if !entry.is_document() && !entry.is_viewable() {
            self.problem = Some(tr_with("No app can open {name}", &[("name", &entry.name)]));
            return Vec::new();
        }
        vec![send("os.open", opens_path(&path, false))]
    }

    fn path_of(&self, name: &str) -> String {
        within(&self.folder, name)
    }
}

fn list(path: &str) -> Command {
    Command::ListDir { path: path.into() }
}
