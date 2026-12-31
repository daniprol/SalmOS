//! What is around the window of a request: the other windows, the apps, and the person's files. With their names
//! in the request, the agent doesn't have to look for them first.

use os_core::MatterState;
use serde_json::{Map, Value, json};

use crate::desktop::DESKTOP_ID;
use crate::runtime::Runtime;

/// How many names of files and folders are in a request, and how many of one folder.
const MAX_NAMES: usize = 60;
const MAX_IN_FOLDER: usize = 12;

impl Runtime {
    /// What the person wrote about themselves in Settings. A run for somebody else must not get it.
    pub(super) fn about_person(&self) -> String {
        self.settings.about_you.trim().into()
    }

    /// The ids of the open windows and of the apps. Nothing for a request about the desktop, whose state has
    /// them.
    pub(super) fn others_in_brief(&self, window_id: &str) -> Value {
        if window_id == DESKTOP_ID {
            return Value::Null;
        }
        let windows: Vec<&str> = self.windows.iter().map(|window| window.id.as_str()).collect();
        let mut others = json!({ "windows": windows, "apps": self.app_ids() });
        self.add_mail(&mut others);
        self.add_parts(&mut others);
        self.add_tells(&mut others);
        others
    }

    /// Says that there are letters to look for, so that nobody opens Mail in vain. Nothing without an account.
    pub(super) fn add_mail(&self, desktop: &mut Value) {
        if self.mail.as_ref().is_some_and(|mail| (mail.is_connected)()) {
            desktop["mail"] = json!("connected");
        }
    }

    /// What the apps in the drawer offer to other windows, as `{ "pulse": { "site": "the name of a site" } }`. The
    /// instructions know Mail and Viewer.
    pub(super) fn add_parts(&self, desktop: &mut Value) {
        let offered = self.drawer.apps().filter(|app| !app.info.parts.is_empty());
        let offered: Map<_, _> =
            offered.map(|app| (app.info.id.clone(), json!(app.info.parts))).collect();
        if !offered.is_empty() {
            desktop["parts"] = offered.into();
        }
    }

    /// What the apps tell, so that the agent can wait for it, and what it works on by itself already.
    pub(super) fn add_tells(&self, desktop: &mut Value) {
        let tells = self.all_tells();
        if !tells.is_empty() {
            desktop["tells"] = json!(tells);
        }
        let open = self.matters.all.iter().filter(|matter| matter.state != MatterState::Over);
        let work: Vec<Value> = open.map(|matter| matter.in_brief()).collect();
        if !work.is_empty() {
            desktop["work"] = work.into();
        }
    }

    /// The names at the top of the folder that a run works in, such as `todo.txt`, and
    /// `trips/ (3): trips/a.md, trips/b.md, trips/old/`. With names alone, small models leave the folder out. Names that are not from the person can be read with `fs_ops`.
    pub(super) fn files_in_brief(&self, id: &str) -> Vec<String> {
        let Ok(names) = self.names_in(id, ".") else { return Vec::new() };
        let mut lines = Vec::new();
        let mut count = 0;
        for name in &names {
            if count >= MAX_NAMES {
                lines.push(format!("and {} more", names.len() - lines.len()));
                break;
            }
            count += 1;
            let folder = name.strip_suffix('/');
            let inside = folder.and_then(|folder| self.names_in(id, folder).ok());
            lines.push(match inside {
                Some(inside) if inside.is_empty() => format!("{name} (empty)"),
                Some(inside) if inside.len() <= MAX_IN_FOLDER => {
                    count += inside.len();
                    format!("{name} ({}): {}", inside.len(), inside.join(", "))
                }
                Some(inside) => {
                    count += MAX_IN_FOLDER;
                    let some = inside[..MAX_IN_FOLDER].join(", ");
                    format!("{name} ({}): {some}, and more", inside.len())
                }
                None => name.clone(),
            });
        }
        lines
    }

    fn names_in(&self, id: &str, folder: &str) -> Result<Vec<String>, os_core::OsError> {
        let listed = self.workspace_of_run(Some(id))?.list(folder)?;
        let entries = listed["entries"].as_array().into_iter().flatten();
        let names = entries.filter_map(|entry| {
            let name = entry["name"].as_str().filter(|name| !name.starts_with('.'))?;
            let path = if folder == "." { name.to_string() } else { format!("{folder}/{name}") };
            let is_dir = entry["is_dir"] == true;
            self.foreign_file(&path)
                .is_empty()
                .then(|| if is_dir { format!("{path}/") } else { path })
        });
        Ok(names.collect())
    }
}
