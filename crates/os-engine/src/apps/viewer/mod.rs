//! Viewer: photos and PDFs. Without a file it lists those of a folder.
//!
//! The app never reads a file itself. It asks for a picture and shows it when `picture_ready`
//! arrives. While one is on its way it asks for no other, so that turning pages quickly doesn't
//! start twenty readers.

use os_core::{
    Actor, App, AppState, Capability, Command, Message, MessageFields, OpenedPicture, OsError,
    PartNames, Picture, PictureFit, UiNode, message_fields, tr,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::file_manager::{Entry, ROOT, folder_and_name, listed_entries, parent, within};
use super::widgets::{dismiss_error, open_app};
use super::{VIEWER_ID, patches_only};
use crate::lua::LuaHooks;

mod view;

#[derive(Default)]
pub struct Viewer {
    model: Model,
    hooks: LuaHooks,
}

#[derive(Serialize)]
struct Model {
    /// Relative to the workspace. `.` is the workspace itself.
    folder: String,
    /// What the list shows: the folders in it, and the files that can be opened here.
    entries: Vec<Entry>,
    /// The name of the open file.
    file: Option<String>,
    /// From 0.
    page: usize,
    pages: usize,
    /// The size in the file: pixels for a photo, points for a page.
    width: u32,
    height: u32,
    fit: PictureFit,
    /// The path and page that are on their way.
    loading: Option<(String, usize)>,
    /// It shows one file in the window of another app, see [`App::parts`].
    #[serde(skip)]
    is_part: bool,
    /// An agent finds no use in millions of numbers.
    #[serde(skip)]
    picture: Option<Picture>,
}

impl Default for Model {
    fn default() -> Self {
        Model {
            folder: ROOT.into(),
            entries: Vec::new(),
            file: None,
            page: 0,
            pages: 0,
            width: 0,
            height: 0,
            fit: PictureFit::Page,
            loading: None,
            is_part: false,
            picture: None,
        }
    }
}

impl App for Viewer {
    fn id(&self) -> &str {
        VIEWER_ID
    }

    fn title(&self) -> &str {
        tr("Viewer")
    }

    fn state_json(&self) -> Value {
        json!(self.model)
    }

    fn available_messages(&self) -> Vec<String> {
        if self.model.is_part {
            let names = ["page_back", "page_forward", "turn_to", "fit", "files_changed"];
            return names.map(String::from).to_vec();
        }
        let names = [
            "open_file",
            "pick",
            "up",
            "list",
            "previous",
            "next",
            "page_back",
            "page_forward",
            "turn_to",
            "fit",
            "files_changed",
        ];
        self.hooks.messages(&names, &self.view())
    }

    fn message_fields(&self) -> MessageFields {
        message_fields(&[
            ("open_file", &[("path", "a picture or PDF, such as `photos/sea.jpg`")]),
            ("turn_to", &[("page", "the number of the page, from 1")]),
        ])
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

    /// A new start brings back the file and the page. The picture follows from `files_changed`.
    fn restore(&mut self, state: &AppState) -> Result<(), OsError> {
        if let Some(folder) = state.model["folder"].as_str() {
            self.model.folder = folder.into();
            self.model.file = state.model["file"].as_str().map(String::from);
            self.model.page = state.model["page"].as_u64().unwrap_or(0) as usize;
        }
        self.hooks.restore(&state.patches)
    }

    fn parts(&self) -> PartNames {
        PartNames::from([("file".into(), "the path of a picture or PDF".into())])
    }

    /// The message `part` follows, with the file.
    fn view_as(&mut self, _name: &str) -> Result<(), OsError> {
        self.model.is_part = true;
        Ok(())
    }

    /// `Desktop` is for removing the error of an earlier file, and for opening the file of a part.
    fn capabilities(&self) -> Vec<Capability> {
        vec![Capability::FsRead, Capability::Desktop]
    }
}

impl Model {
    fn update(&mut self, msg: &Message) -> Vec<Command> {
        match msg.msg_type.as_str() {
            "part" if self.is_part && msg.actor == Actor::System => {
                return self.show_file(msg.text("show").unwrap_or_default());
            }
            "open_whole" if self.is_part => {
                let path = self.file.as_deref().map(|name| self.path_of(name));
                let open = |path| open_app(VIEWER_ID, "open_file", json!({ "path": path }), true);
                return path.map(open).into_iter().collect();
            }
            // Which file it is, the window around it says.
            "open_file" | "pick" | "up" | "list" | "previous" | "next" if self.is_part => {}
            // Only the OS reads files. Anybody else could show a picture that is not there.
            "picture_ready" | "effect_failed" if msg.actor != Actor::System => {}
            "picture_ready" => return self.show(msg),
            "effect_failed" if msg.text("cmd") == Some("open_picture") => {
                let failed = self.loading.take();
                if failed != self.wanted() {
                    return self.load();
                }
                self.picture = None;
            }
            // Somebody deleted the folder.
            "effect_failed" if self.folder != ROOT => return self.go(ROOT.into()),
            // The folder can be one that the window around it doesn't use.
            "files_changed" if self.is_part => return self.load(),
            "files_changed" => return vec![self.list()],
            "dir_listed" => return self.show_listing(msg),

            "open_file" => {
                return msg.text("path").map_or(Vec::new(), |path| self.show_file(path));
            }
            "pick" => {
                let entry = msg.index("index").and_then(|index| self.entries.get(index)).cloned();
                match entry {
                    Some(Entry { name, is_dir: true, .. }) => return self.go(self.path_of(&name)),
                    Some(Entry { name, .. }) => return self.open(name),
                    None => {}
                }
            }
            "up" => return self.go(parent(&self.folder).into()),
            "list" => {
                (self.file, self.picture) = (None, None);
                return vec![dismiss_error()];
            }
            "previous" => return self.open_neighbor(-1),
            "next" => return self.open_neighbor(1),
            "page_back" => return self.turn_to(self.page.saturating_sub(1)),
            "page_forward" => return self.turn_to(self.page + 1),
            // People and agents count pages from 1.
            "turn_to" => {
                let number = msg.index("page").or_else(|| msg.text("value")?.trim().parse().ok());
                return number.map_or(Vec::new(), |number| self.turn_to(number.saturating_sub(1)));
            }
            "fit" => {
                let is_page = self.fit == PictureFit::Page;
                self.fit = if is_page { PictureFit::Width } else { PictureFit::Page };
            }
            _ => {}
        }
        Vec::new()
    }

    /// Without a path, a part waits for one.
    fn show_file(&mut self, path: &str) -> Vec<Command> {
        if path.is_empty() {
            (self.file, self.picture) = (None, None);
            return Vec::new();
        }
        let (folder, name) = folder_and_name(path);
        self.folder = folder.into();
        let mut commands = self.open(name.into());
        if !self.is_part {
            commands.push(self.list());
        }
        commands
    }

    fn go(&mut self, folder: String) -> Vec<Command> {
        let is_part = self.is_part;
        *self = Model { folder, is_part, loading: self.loading.take(), ..Model::default() };
        vec![self.list()]
    }

    /// A photo starts whole, and a document as wide as the window, because one wants to read it.
    fn open(&mut self, name: String) -> Vec<Command> {
        let is_document = name.to_lowercase().ends_with(".pdf");
        self.fit = if is_document { PictureFit::Width } else { PictureFit::Page };
        (self.file, self.page, self.pages, self.picture) = (Some(name), 0, 0, None);
        self.load()
    }

    /// The file before or after this one, in the order of the list.
    fn open_neighbor(&mut self, step: isize) -> Vec<Command> {
        match self.neighbor(step) {
            Some(name) => self.open(name),
            None => Vec::new(),
        }
    }

    fn neighbor(&self, step: isize) -> Option<String> {
        let (index, files) = self.place()?;
        Some(files.get(index.checked_add_signed(step)?)?.to_string())
    }

    /// Where the open file is among the files of its folder.
    fn place(&self) -> Option<(usize, Vec<&str>)> {
        let files = self.entries.iter().filter(|entry| !entry.is_dir);
        let files: Vec<&str> = files.map(|entry| entry.name.as_str()).collect();
        let index = files.iter().position(|name| Some(*name) == self.file.as_deref())?;
        Some((index, files))
    }

    fn turn_to(&mut self, page: usize) -> Vec<Command> {
        let page = page.min(self.pages.saturating_sub(1));
        if page == self.page {
            return Vec::new();
        }
        self.page = page;
        self.load()
    }

    /// What should be on the screen.
    fn wanted(&self) -> Option<(String, usize)> {
        Some((self.path_of(self.file.as_deref()?), self.page))
    }

    fn load(&mut self) -> Vec<Command> {
        let (None, Some((path, page))) = (&self.loading, self.wanted()) else { return Vec::new() };
        self.loading = Some((path.clone(), page));
        vec![Command::OpenPicture { path, page }]
    }

    fn show(&mut self, msg: &Message) -> Vec<Command> {
        let loaded = self.loading.take();
        if loaded != self.wanted() {
            return self.load();
        }
        let Ok(opened) = OpenedPicture::deserialize(&msg.payload) else { return Vec::new() };
        let OpenedPicture { picture, page, pages, width, height } = opened;
        self.picture = Some(picture);
        (self.page, self.pages, self.width, self.height) = (page, pages, width, height);
        vec![dismiss_error()]
    }

    /// Reads the open file again when it changed.
    fn show_listing(&mut self, msg: &Message) -> Vec<Command> {
        if msg.text("path") != Some(&self.folder) {
            return Vec::new();
        }
        let entries = listed_entries(msg);
        let find = |entries: &[Entry]| {
            entries.iter().find(|entry| Some(&entry.name) == self.file.as_ref()).cloned()
        };
        let (before, now) = (find(&self.entries), find(&entries));
        self.entries =
            entries.into_iter().filter(|entry| entry.is_dir || entry.is_viewable()).collect();
        let is_new = self.picture.is_none() || (before.is_some() && before != now);
        if now.is_some() && is_new { self.load() } else { Vec::new() }
    }

    fn list(&self) -> Command {
        Command::ListDir { path: self.folder.clone() }
    }

    fn path_of(&self, name: &str) -> String {
        within(&self.folder, name)
    }
}
