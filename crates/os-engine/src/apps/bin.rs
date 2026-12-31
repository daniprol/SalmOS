//! Bin: what was deleted in the workspace, until somebody empties it.
//!
//! The things are where Undo keeps them. So Undo still works for what is here, and no longer for what was
//! deleted for good.

use os_core::{
    App, AppState, Capability, Command, IconName, MenuItem, Message, OsError, UiNode, WidgetMenu,
    tr, tr_with,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::file_manager::{day_text, size_text};
use super::widgets::{button, chosen_rows, dim, kept_or_next, note, page, row, with_menus};
use super::{BIN_ID, file_icon, patches_only};
use crate::lua::LuaHooks;

#[derive(Default)]
pub struct Bin {
    model: Model,
    hooks: LuaHooks,
}

#[derive(Default, Serialize)]
struct Model {
    /// The latest first.
    entries: Vec<Deleted>,
    /// The `item` of the selected ones.
    selected: Vec<String>,
    /// The one that the person clicked last.
    cursor: Option<String>,
}

#[derive(Clone, Serialize, Deserialize)]
struct Deleted {
    /// Its name in the bin. Two files with the same name can be here.
    item: String,
    name: String,
    /// Where it was.
    path: String,
    is_dir: bool,
    size: u64,
    /// Such as `2026-12-25 19:30`.
    deleted: String,
}

impl App for Bin {
    fn id(&self) -> &str {
        BIN_ID
    }

    fn title(&self) -> &str {
        tr("Bin")
    }

    fn state_json(&self) -> Value {
        json!(self.model)
    }

    fn available_messages(&self) -> Vec<String> {
        let names = ["pick", "restore", "delete", "empty", "files_changed"];
        self.hooks.messages(&names, &self.view())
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

    fn restore(&mut self, state: &AppState) -> Result<(), OsError> {
        self.hooks.restore(&state.patches)
    }

    fn capabilities(&self) -> Vec<Capability> {
        vec![Capability::FsDelete]
    }
}

impl Model {
    fn update(&mut self, msg: &Message) -> Vec<Command> {
        match msg.msg_type.as_str() {
            "files_changed" => return vec![Command::ListBin],
            "bin_listed" => {
                let entries = msg.payload["entries"].clone();
                let new: Vec<Deleted> = serde_json::from_value(entries).unwrap_or_default();
                let old: Vec<&str> = self.entries.iter().map(|entry| entry.item.as_str()).collect();
                let is_there = |item: &str| new.iter().any(|entry| entry.item == item);
                self.selected = kept_or_next(&old, &self.selected, is_there);
                self.entries = new;
            }
            "pick" => {
                let item = |row: usize| self.entries.get(row).map(|entry| entry.item.clone());
                let selected = chosen_rows(msg).into_iter().filter_map(item).collect();
                self.cursor = msg.index("index").and_then(item);
                self.selected = selected;
            }
            "restore" => {
                let items = self.selected.iter().cloned();
                return items.map(|item| Command::RestorePath { item }).collect();
            }
            "delete" if !self.selected.is_empty() => {
                return vec![Command::EmptyBin { items: self.selected.clone() }];
            }
            "empty" if !self.entries.is_empty() => {
                let items = self.entries.iter().map(|entry| entry.item.clone()).collect();
                return vec![Command::EmptyBin { items }];
            }
            _ => {}
        }
        Vec::new()
    }

    fn view(&self) -> UiNode {
        let (has_any, has_chosen) = (!self.entries.is_empty(), !self.selected.is_empty());
        let toolbar = row(vec![
            button("restore", tr("Put back"), has_chosen),
            button("delete", tr("Delete for good"), has_chosen),
            note(""),
            button("empty", tr("Empty the bin"), has_any),
        ]);
        let of_things = vec![
            MenuItem::new("restore", tr("Put back"), IconName::Undo).enabled(has_chosen),
            MenuItem::line(),
            MenuItem::new("delete", tr("Delete for good"), IconName::Trash)
                .keys("delete backspace")
                .enabled(has_chosen),
        ];
        let of_bin =
            vec![MenuItem::new("empty", tr("Empty the bin"), IconName::Trash).enabled(has_any)];
        let content = if has_any { self.table() } else { dim(tr("What you delete goes here")) };
        let window = page(tr("Bin"), 660, 400, vec![toolbar, content, dim(self.status())]);
        with_menus(window, vec![WidgetMenu::new("pick", of_things), WidgetMenu::new("", of_bin)])
    }

    fn table(&self) -> UiNode {
        let cells = |entry: &Deleted| {
            let size = if entry.is_dir { String::new() } else { size_text(entry.size) };
            let folder = entry.path.rsplit_once('/').map_or(tr("Home"), |(folder, _)| folder);
            vec![entry.name.clone(), folder.into(), day_text(&entry.deleted), size]
        };
        let rows = self.entries.iter().enumerate();
        let selected: Vec<usize> = rows
            .filter(|(_, entry)| self.selected.contains(&entry.item))
            .map(|(index, _)| index)
            .collect();
        let cursor = self.entries.iter().position(|it| Some(&it.item) == self.cursor.as_ref());
        UiNode::Table {
            id: "pick".into(),
            headers: [tr("Name"), tr("Was in"), tr("Deleted"), tr("Size")].map(String::from).into(),
            rows: self.entries.iter().map(cells).collect(),
            icons: self.entries.iter().map(|it| file_icon(&it.name, it.is_dir)).collect(),
            selected_index: cursor.or(selected.first().copied()),
            selected: Some(selected),
            drops: Vec::new(),
            gives: Vec::new(),
            tones: Vec::new(),
            tone_column: None,
        }
    }

    fn status(&self) -> String {
        let count = match self.entries.len() {
            0 => return tr("The bin is empty").into(),
            1 => tr("1 item").into(),
            count => tr_with("{count} items", &[("count", &count)]),
        };
        match self.selected.len() {
            0 => count,
            many => tr_with("{count}, {many} selected", &[("count", &count), ("many", &many)]),
        }
    }
}
