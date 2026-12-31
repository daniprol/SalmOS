//! The search in the open folder and everything below it, by name and by text.

use os_core::{Actor, Command, Message, UiNode, tr, tr_with};
use serde::{Deserialize, Serialize};

use super::{HOME, Model, ROOT};
use crate::apps::file_kinds::{file_icon, opens_path};
use crate::apps::widgets::{dim, send, shorten};

const MAX_LINE: usize = 80;

#[derive(Default, Serialize)]
pub struct Finding {
    pub words: String,
    pub hits: Vec<Hit>,
    pub selected: Option<usize>,
    /// The words that the hits are for. The answer to newer ones is on its way.
    answered: String,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Hit {
    pub path: String,
    pub is_dir: bool,
    /// The line with the words, when they are not in the name.
    #[serde(default)]
    pub text: String,
}

impl Model {
    /// Handles what is about the search. `None` for all other messages.
    pub fn update_search(&mut self, msg: &Message) -> Option<Vec<Command>> {
        let folder = self.folder.clone();
        match (msg.msg_type.as_str(), &mut self.finding) {
            ("search", finding) => {
                *finding = if finding.is_none() { Some(Finding::default()) } else { None };
                self.naming = None;
                Some(Vec::new())
            }
            ("find", finding) => {
                let finding = finding.get_or_insert_default();
                if msg.payload.get("submit").is_some() {
                    let first = finding.selected.unwrap_or(0);
                    return Some(self.open_hit(first));
                }
                finding.words = msg.text("value").unwrap_or_default().into();
                Some(finding.look(&folder))
            }
            ("files_found", Some(finding)) if msg.actor == Actor::System => {
                // A slow answer to earlier words is of no use.
                if msg.text("words") == Some(&finding.words) {
                    let found = msg.payload.get("found").cloned().unwrap_or_default();
                    finding.hits = serde_json::from_value(found).unwrap_or_default();
                    finding.answered = finding.words.clone();
                    finding.selected = None;
                }
                Some(Vec::new())
            }
            ("hit", Some(finding)) => {
                let index = msg.index("index").filter(|index| *index < finding.hits.len())?;
                finding.selected = Some(index);
                let is_double_click = msg.payload.get("open").is_some();
                Some(if is_double_click { self.open_hit(index) } else { Vec::new() })
            }
            ("open_hit", Some(finding)) => {
                let index = finding.selected.unwrap_or(0);
                Some(self.open_hit(index))
            }
            ("show_hit", Some(finding)) => {
                let hit = finding.hits.get(finding.selected.unwrap_or(0)).cloned();
                Some(hit.map(|hit| self.show(&hit.path, false)).unwrap_or_default())
            }
            // The folder behind the search changes too.
            ("files_changed", Some(finding)) => {
                let mut commands = finding.look(&folder);
                commands.extend(self.list_again());
                Some(commands)
            }
            _ => None,
        }
    }

    /// A folder and what no app can show open here, so they end the search.
    fn open_hit(&mut self, index: usize) -> Vec<Command> {
        let hit = self.finding.as_ref().and_then(|finding| finding.hits.get(index)).cloned();
        let Some(Hit { path, is_dir, .. }) = hit else { return Vec::new() };
        let opens = opens_path(&path, is_dir);
        if opens["app"] == super::FILES_ID {
            return self.show(&path, is_dir);
        }
        vec![send("os.open", opens)]
    }
}

impl Finding {
    fn look(&mut self, folder: &str) -> Vec<Command> {
        if self.words.trim().is_empty() {
            (self.hits, self.selected) = (Vec::new(), None);
            self.answered.clone_from(&self.words);
            return Vec::new();
        }
        vec![Command::FindFiles {
            path: folder.into(),
            words: self.words.clone(),
            every_line: false,
        }]
    }

    pub fn status(&self, folder: &str) -> String {
        let place = folder.rsplit('/').next().filter(|name| *name != ROOT).unwrap_or(tr(HOME));
        match self.hits.len() {
            _ if self.words.trim().is_empty() => {
                tr_with("Searches names and texts in {place}", &[("place", &place)])
            }
            _ if self.answered != self.words => tr("Searching…").into(),
            0 => tr_with("Nothing found in {place}", &[("place", &place)]),
            1 => tr_with("1 found in {place}. Enter opens it", &[("place", &place)]),
            count if self.selected.is_none() => tr_with(
                "{count} found in {place}. Enter opens the first one",
                &[("count", &count), ("place", &place)],
            ),
            count => tr_with("{count} found in {place}", &[("count", &count), ("place", &place)]),
        }
    }

    pub fn view(&self) -> UiNode {
        if self.hits.is_empty() {
            return dim("");
        }
        let row = |hit: &Hit| {
            let (folder, name) = hit.path.rsplit_once('/').unwrap_or((tr(HOME), &hit.path));
            vec![name.into(), folder.into(), shorten(&hit.text, MAX_LINE)]
        };
        let name = |hit: &Hit| hit.path.rsplit('/').next().unwrap_or_default().to_string();
        UiNode::Table {
            selected: None,
            drops: Vec::new(),
            gives: Vec::new(),
            id: "hit".into(),
            headers: [tr("Name"), tr("Folder"), tr("Line")].map(String::from).to_vec(),
            rows: self.hits.iter().map(row).collect(),
            icons: self.hits.iter().map(|hit| file_icon(&name(hit), hit.is_dir)).collect(),
            // Enter opens the first one, so it looks chosen.
            selected_index: self.selected.or(Some(0)),
            tones: Vec::new(),
            tone_column: None,
        }
    }
}
