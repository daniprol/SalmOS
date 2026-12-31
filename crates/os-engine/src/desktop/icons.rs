//! The icons on the desktop: which there are, their order, and what a right click on them offers.
//!
//! They are in the settings and not in the history, because a person presses undo to get their work back,
//! and not an icon.

use os_core::{CopiedFiles, IconName, Icons, MenuItem, Message, OsError, UiNode, WidgetMenu, tr};
use serde_json::{Value, json};

use super::{folder_of, text};
use crate::apps::{DRAWER_ID, PEOPLE_ID, SETTINGS_ID, file_icon, opens_path};
use crate::effects::space_files::inside;
use crate::runtime::Runtime;

/// An app, by its id.
const APP: &str = "os.open:";
/// A file or folder of the workspace, by its path.
const FILE: &str = "os.open_path:";
/// More would not fit on any screen.
const MAX_ICONS: usize = 200;

impl Runtime {
    pub(super) fn icons(&self) -> Vec<UiNode> {
        self.icon_ids().iter().filter_map(|id| self.icon(id)).collect()
    }

    /// Those that the person arranged, and then the other apps of SalmOS. So a new one is always seen.
    fn icon_ids(&self) -> Vec<String> {
        let Icons { order, hidden } = &self.settings.icons;
        let apps = self.registry.infos().into_iter().map(|app| format!("{APP}{}", app.id));
        let others = apps.filter(|id| !order.contains(id) && !hidden.contains(id));
        order.iter().cloned().chain(others).filter(|id| self.icon(id).is_some()).collect()
    }

    /// `None` for an app or a file that is not there. The icon comes back with it.
    fn icon(&self, id: &str) -> Option<UiNode> {
        let (name, label) = if let Some(app) = id.strip_prefix(APP) {
            let saved = self.drawer.apps().map(|app| app.info.clone());
            let info = self.registry.infos().into_iter().chain(saved).find(|it| it.id == app)?;
            let label = match self.circle.news() {
                news if news > 0 && app == PEOPLE_ID => format!("{} ({news})", info.title),
                _ => info.title,
            };
            (info.icon, label)
        } else {
            let path = id.strip_prefix(FILE)?;
            let name = path.rsplit('/').next().unwrap_or(path);
            if !self.workspace.exists(path) {
                return None;
            }
            (file_icon(name, self.workspace.folder(path).is_ok()), name.into())
        };
        Some(UiNode::Icon { id: id.into(), name, label })
    }

    pub(super) fn icon_menus(&self, icons: &[UiNode]) -> Vec<WidgetMenu> {
        let of_icon = |id: &str| {
            WidgetMenu::new(
                id,
                vec![
                    MenuItem::new(id, tr("Open"), IconName::Play).keys("enter"),
                    MenuItem::line(),
                    MenuItem::new(
                        format!("os.unpin:{id}"),
                        tr("Remove from the desktop"),
                        IconName::Close,
                    )
                    .keys("delete backspace"),
                ],
            )
        };
        let of_desktop = vec![
            MenuItem::new(format!("{APP}{DRAWER_ID}"), tr("Find more apps"), IconName::Apps),
            MenuItem::new("os.reset_icons", tr("Put all apps back"), IconName::Reload)
                .enabled(!self.settings.icons.hidden.is_empty()),
            MenuItem::line(),
            MenuItem::new(format!("{APP}{SETTINGS_ID}"), tr("Change the look"), IconName::Palette),
        ];
        let icons = icons.iter().filter_map(UiNode::id).map(of_icon);
        icons.chain([WidgetMenu::new("", of_desktop)]).collect()
    }

    /// `os.pin`, `os.unpin` and `os.reset_icons`.
    pub(super) fn change_icons(&mut self, message: &Message) -> Result<(), OsError> {
        let mut icons = self.settings.icons.clone();
        if message.msg_type == "os.reset_icons" {
            icons.hidden.clear();
            return self.keep_icons(icons);
        }
        let id = text(message, "arg")?;
        let file = id.strip_prefix(FILE);
        let file = file.map(|path| format!("{FILE}{}", self.whole_path(&message.window_id, path)));
        let id = file.as_deref().unwrap_or(id);
        icons.hidden.retain(|other| other != id);
        if message.msg_type == "os.pin" {
            if self.icon(id).is_none() {
                return Err(OsError::Invalid(format!("the desktop can't show `{id}`")));
            }
            icons.order = self.order_with(id, message.index("at"));
            if icons.order.len() > MAX_ICONS {
                icons.order.retain(|other| self.icon(other).is_some());
            }
            if icons.order.len() > MAX_ICONS {
                return Err(OsError::Invalid(tr("there are too many icons").into()));
            }
        } else {
            icons.order.retain(|other| other != id);
            let is_app = id.strip_prefix(APP).is_some_and(|app| self.registry.has(app));
            icons.hidden.extend(is_app.then(|| id.to_string()));
        }
        self.keep_icons(icons)
    }

    /// The order with an icon at this place among those that people see. A file that is not there now keeps
    /// its place, because it can come back.
    fn order_with(&self, id: &str, at: Option<usize>) -> Vec<String> {
        let shown = self.icon_ids();
        let mut order = self.settings.icons.order.clone();
        order.extend(shown.iter().filter(|it| !self.settings.icons.order.contains(it)).cloned());
        let old = shown.iter().position(|other| other == id);
        let others: Vec<&String> = shown.iter().filter(|other| *other != id).collect();
        order.retain(|other| other != id);
        let next = at.or(old).and_then(|at| others.get(at));
        let place = next.and_then(|next| order.iter().position(|other| other == *next));
        order.insert(place.unwrap_or(order.len()), id.into());
        order
    }

    fn keep_icons(&mut self, icons: Icons) -> Result<(), OsError> {
        self.settings.icons = icons;
        self.save_settings()
    }

    /// A file or folder has another path now, and so has everything in it.
    pub(crate) fn move_icons(&mut self, path: &str, new_path: &str) -> Result<(), OsError> {
        // In the trash it is gone, but it keeps its place.
        if new_path.starts_with(".trash/") {
            return Ok(());
        }
        let mut icons = self.settings.icons.clone();
        for id in &mut icons.order {
            let rest = id.strip_prefix(FILE).and_then(|it| it.strip_prefix(path));
            if let Some(rest) = rest.filter(|rest| rest.is_empty() || rest.starts_with('/')) {
                *id = format!("{FILE}{new_path}{rest}");
            }
        }
        if icons == self.settings.icons { Ok(()) } else { self.keep_icons(icons) }
    }

    /// The `os.open` that a click on a file means.
    pub(crate) fn opening(&mut self, message: &Message) -> Result<Value, OsError> {
        let path = self.whole_path(&message.window_id, text(message, "path")?);
        if !self.workspace.exists(&path) {
            return Err(OsError::File(format!("`{path}` does not exist")));
        }
        let is_folder = self.workspace.folder(&path).is_ok();
        // The window opens in the workspace on the screen, and there it knows only the folder of that.
        let folder = self.current_space().and_then(folder_of);
        let inner = folder.as_deref().and_then(|folder| inside(folder, &path));
        if inner.is_none() && self.current_space().is_some() {
            self.go_to(None);
        }
        let mut opens = opens_path(inner.unwrap_or(&path), is_folder);
        if let Some(line) = message.payload["line"].as_u64() {
            opens["message"]["payload"]["line"] = line.into();
        }
        Ok(opens)
    }

    /// `os.copy_files`: remembers what the person wants to paste.
    pub(super) fn copy_files(&mut self, message: &Message) -> Result<(), OsError> {
        let files = serde_json::from_value(json!({
            "paths": message.payload["paths"],
            "cut": message.payload["cut"] == true,
        }));
        let mut files: CopiedFiles =
            files.map_err(|_| OsError::Invalid("the message needs `paths`".into()))?;
        for path in &mut files.paths {
            *path = self.whole_path(&message.window_id, path);
        }
        self.files_to_copy = Some(files.paths.clone());
        self.copied_files = files;
        Ok(())
    }
}
