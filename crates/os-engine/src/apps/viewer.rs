//! Viewer: photos and PDFs. Without a file it lists those of a folder.
//!
//! The app never reads a file itself. It asks for a picture and shows it when `picture_ready`
//! arrives. While one is on its way it asks for no other, so that turning pages quickly doesn't
//! start twenty readers.

use os_core::{
    Actor, App, AppState, Capability, Command, IconName, Message, MessageFields, OpenedPicture,
    OsError, Picture, PictureFit, UiNode, message_fields, tr, tr_with,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::file_manager::Entry;
use super::widgets::{bitmap, dim, icon_list, page, scroll, send, text};
use super::{VIEWER_ID, patches_only};
use crate::lua::LuaHooks;

const ROOT: &str = ".";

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

    /// A new start brings back the file and the page. The picture follows from `files_changed`.
    fn restore(&mut self, state: &AppState) -> Result<(), OsError> {
        if let Some(folder) = state.model["folder"].as_str() {
            self.model.folder = folder.into();
            self.model.file = state.model["file"].as_str().map(String::from);
            self.model.page = state.model["page"].as_u64().unwrap_or(0) as usize;
        }
        self.hooks.restore(&state.patches)
    }

    /// `Desktop` is for removing the error of an earlier file.
    fn capabilities(&self) -> Vec<Capability> {
        vec![Capability::FsRead, Capability::Desktop]
    }
}

impl Model {
    fn update(&mut self, msg: &Message) -> Vec<Command> {
        match msg.msg_type.as_str() {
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
            "files_changed" => return vec![self.list()],
            "dir_listed" => return self.show_listing(msg),

            "open_file" => {
                let Some(path) = msg.text("path") else { return Vec::new() };
                let (folder, name) = path.rsplit_once('/').unwrap_or((ROOT, path));
                self.folder = folder.into();
                let mut commands = self.open(name.into());
                commands.push(self.list());
                return commands;
            }
            "pick" => {
                let entry = msg.index("index").and_then(|index| self.entries.get(index)).cloned();
                match entry {
                    Some(Entry { name, is_dir: true, .. }) => return self.go(self.path_of(&name)),
                    Some(Entry { name, .. }) => return self.open(name),
                    None => {}
                }
            }
            "up" => {
                let parent = self.folder.rsplit_once('/').map_or(ROOT, |(parent, _)| parent);
                return self.go(parent.into());
            }
            "list" => {
                (self.file, self.picture) = (None, None);
                return vec![send("os.dismiss_error", json!({}))];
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

    fn go(&mut self, folder: String) -> Vec<Command> {
        *self = Model { folder, loading: self.loading.take(), ..Model::default() };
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
        vec![send("os.dismiss_error", json!({}))]
    }

    /// Reads the open file again when it changed.
    fn show_listing(&mut self, msg: &Message) -> Vec<Command> {
        if msg.text("path") != Some(&self.folder) {
            return Vec::new();
        }
        let entries = msg.payload.get("entries").cloned().unwrap_or_default();
        let entries: Vec<Entry> = serde_json::from_value(entries).unwrap_or_default();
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
        if self.folder == ROOT { name.into() } else { format!("{}/{name}", self.folder) }
    }
}

impl Model {
    fn view(&self) -> UiNode {
        let content = match (&self.file, &self.picture) {
            (None, _) if self.entries.is_empty() => {
                scroll("empty", vec![dim(tr("There are no pictures or PDFs here"))])
            }
            (None, _) => {
                let rows = self.entries.iter().map(|entry| (entry.icon(), entry.name.clone()));
                icon_list("pick", rows, None)
            }
            (Some(_), None) => {
                let words = if self.loading.is_some() {
                    tr("Opening…")
                } else {
                    tr("This file can't be shown")
                };
                scroll("empty", vec![dim(words)])
            }
            (Some(file), Some(picture)) => {
                let shown = bitmap(picture.clone(), self.fit);
                match self.fit {
                    // Every page starts at its top.
                    PictureFit::Width => scroll(&format!("page:{file}:{}", self.page), vec![shown]),
                    _ => shown,
                }
            }
        };
        let title = self.file.as_deref().unwrap_or(tr("Viewer"));
        page(title, 720, 540, vec![self.toolbar(), content, dim(self.status())])
    }

    fn toolbar(&self) -> UiNode {
        let name = |name: &str| text(name, Default::default());
        if self.file.is_none() {
            let place = if self.folder == ROOT { tr("Home") } else { &self.folder };
            let up = UiNode::icon_button("up", IconName::Up, tr("Up"), self.folder != ROOT);
            return UiNode::Row { gap: None, children: vec![up, name(place)] };
        }
        let button = UiNode::icon_button;
        // In a document the arrows turn its pages, and otherwise they go through the files.
        let (back, forward) = if self.pages > 1 {
            let has_next = self.page + 1 < self.pages;
            (
                button("page_back", IconName::Back, tr("Previous page"), self.page > 0),
                button("page_forward", IconName::Forward, tr("Next page"), has_next),
            )
        } else {
            let (before, after) = (self.neighbor(-1).is_some(), self.neighbor(1).is_some());
            (
                button("previous", IconName::Back, tr("Previous file"), before),
                button("next", IconName::Forward, tr("Next file"), after),
            )
        };
        let mut fit = button("fit", IconName::Fit, tr("As wide as the window"), true);
        if let UiNode::Button { active, .. } = &mut fit {
            *active = self.fit == PictureFit::Width;
        }
        let list = button("list", IconName::Menu, tr("All files"), true);
        UiNode::Row {
            gap: None,
            children: vec![list, back, forward, name(&self.where_it_is()), fit],
        }
    }

    /// The line at the bottom.
    fn status(&self) -> String {
        if self.file.is_none() {
            let files = self.entries.iter().filter(|entry| !entry.is_dir).count();
            return if files == 1 {
                tr("1 file").into()
            } else {
                tr_with("{count} files", &[("count", &files)])
            };
        }
        match self.picture {
            Some(_) if self.pages > 1 => tr_with("{count} pages", &[("count", &self.pages)]),
            Some(_) => format!("{} × {}", self.width, self.height),
            None => String::new(),
        }
    }

    /// The page of a document, or else the place of the file in its folder. The title of the window
    /// has the name already.
    fn where_it_is(&self) -> String {
        if self.pages > 1 {
            return tr_with(
                "Page {number} of {count}",
                &[("number", &(self.page + 1)), ("count", &self.pages)],
            );
        }
        match self.place().filter(|(_, files)| files.len() > 1) {
            Some((index, files)) => tr_with(
                "File {number} of {count}",
                &[("number", &(index + 1)), ("count", &files.len())],
            ),
            None => String::new(),
        }
    }
}
