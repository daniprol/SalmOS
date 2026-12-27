//! What the person's agent may read when somebody else's agent asks. One checkbox for each folder.

use os_core::{Command, Message, UiNode, tr};
use serde::Serialize;

use crate::apps::widgets::{button, dim, input, row, section, spaced};

/// More would hide the rest of the page. The person can type the others.
const MAX_SHOWN: usize = 12;

#[derive(Default, Serialize)]
pub struct Model {
    /// The folders right in the workspace.
    known: Vec<String>,
}

impl Model {
    pub fn update(&mut self, msg: &Message) -> Vec<Command> {
        if msg.msg_type == "files_changed" {
            return vec![Command::ListDir { path: ".".into() }];
        }
        if msg.payload["path"] == "." {
            let entries = msg.payload["entries"].as_array().into_iter().flatten();
            let folders = entries.filter(|it| it["is_dir"] == true);
            let names = folders.filter_map(|it| it["name"].as_str());
            self.known = names.filter(|it| !it.starts_with('.')).map(String::from).collect();
        }
        Vec::new()
    }

    /// The ids of the widgets begin with `page`, which is `person` or `group`.
    pub fn view(&self, page: &str, draft: &str, chosen: &[String]) -> UiNode {
        let others = self.known.iter().filter(|it| !chosen.contains(it));
        let others = others.take(MAX_SHOWN.saturating_sub(chosen.len()));
        let boxes = chosen.iter().map(|it| (it, true)).chain(others.map(|it| (it, false)));
        let boxes = boxes.map(|(folder, checked)| UiNode::Checkbox {
            id: format!("{page}_folder:{folder}"),
            label: folder.clone(),
            checked,
            done_style: false,
        });
        let another = row(vec![
            input(&format!("{page}_path"), draft, tr("Another folder, such as trips/lisbon")),
            button(&format!("{page}_folder"), tr("Add"), !draft.trim().is_empty()),
        ]);
        let mut parts = vec![spaced(6, boxes.collect()), another];
        if chosen.is_empty() {
            parts.insert(0, dim(tr("Nothing yet, so you answer yourself.")));
        }
        section(tr("Your agent may answer from"), parts)
    }
}

/// The folders after a click on one of the widgets above.
pub fn chosen_after(msg: &Message, draft: &str, chosen: &[String]) -> Vec<String> {
    let folder = msg.text("arg").unwrap_or(draft).trim().trim_matches('/');
    let mut folders: Vec<String> = chosen.iter().filter(|it| *it != folder).cloned().collect();
    if msg.payload["checked"] != false && !folder.is_empty() {
        folders.push(folder.into());
    }
    folders
}
