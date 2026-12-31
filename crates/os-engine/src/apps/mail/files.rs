//! Files of the workspace for a letter that the person writes.

use os_core::{Command, MailAction, Message, Takes, tr};
use serde_json::Value;

use super::model::{Model, Page, mail};

/// How many files are offered.
const MAX_FOUND: usize = 50;

/// What the person dropped on the window or pasted. The number of the letter is behind it, because the copies can
/// arrive when another letter is on the screen.
pub const ATTACH_FILES: &str = "attach_files";

/// Choosing a file of the workspace.
#[derive(Default)]
pub struct FilePicker {
    pub words: String,
    pub paths: Vec<String>,
    /// The words that `paths` are for.
    pub answered: String,
}

impl Model {
    /// The person chose files for the letter on the screen.
    pub fn attach(&mut self, paths: &[String]) -> Vec<Command> {
        let Some(writing) = self.writing() else { return Vec::new() };
        (writing.files, writing.is_untouched) = (None, false);
        match writing.draft.id {
            0 => {
                writing.waits.extend_from_slice(paths);
                writing.save()
            }
            draft => {
                let attach = |path: &String| MailAction::AttachFile { draft, path: path.clone() };
                paths.iter().map(attach).map(mail).collect()
            }
        }
    }

    /// While somebody writes, every file goes into the letter.
    pub fn takes(&self) -> Vec<Takes> {
        let Page::Write(writing) = &self.page else { return Vec::new() };
        let id = format!("{ATTACH_FILES}:{}", writing.number);
        let label = tr("Attach to the letter").into();
        vec![Takes { id, label, endings: vec!["*".into()], ..Takes::default() }]
    }

    pub fn attach_brought(&mut self, msg: &Message) -> Vec<Command> {
        let number = msg.text("arg").and_then(|number| number.parse().ok());
        if self.writing().map(|writing| writing.number) != number {
            return Vec::new();
        }
        self.attach(&paths_in(msg))
    }

    /// The same for an agent, which may leave out the number of the letter. What follows from a save has the rights of
    /// whoever caused it, so the file of an agent must not wait for a save of the person.
    pub fn attach_for_agent(&mut self, msg: &Message) -> Result<Vec<Command>, String> {
        let paths = paths_in(msg);
        if paths.is_empty() {
            return Err("the message needs `paths`, a list of files".into());
        }
        let writing = self.writing().ok_or("no letter is open for writing")?;
        if msg.text("arg").is_some_and(|number| number != writing.number.to_string()) {
            return Err("another letter is open now".into());
        }
        let is_ready = writing.on_way.is_none() && !writing.draft.account.is_empty();
        if writing.draft.id == 0 && !is_ready {
            return Err("the letter is being saved for the first time. Try again".into());
        }
        Ok(self.attach(&paths))
    }

    /// Files whose names have these words.
    pub fn look_for_files(&mut self, msg: &Message) -> Vec<Command> {
        let Some(picker) = self.writing().and_then(|writing| writing.files.as_mut()) else {
            return Vec::new();
        };
        picker.words = msg.text("value").unwrap_or_default().into();
        if picker.words.trim().is_empty() {
            picker.paths.clear();
            return Vec::new();
        }
        vec![Command::FindFiles {
            path: ".".into(),
            words: picker.words.clone(),
            every_line: false,
        }]
    }

    pub fn show_found_files(&mut self, found: &Value) {
        let picker = self.writing().and_then(|writing| writing.files.as_mut());
        let Some(picker) = picker.filter(|picker| found["words"] == *picker.words) else { return };
        let files = found["found"].as_array().into_iter().flatten();
        let is_file = |it: &&Value| it["is_dir"] != true && it["line"].is_null();
        let paths = files.filter(is_file).filter_map(|it| it["path"].as_str().map(String::from));
        picker.paths = paths.take(MAX_FOUND).collect();
        picker.answered.clone_from(&picker.words);
    }
}

fn paths_in(msg: &Message) -> Vec<String> {
    serde_json::from_value(msg.payload["paths"].clone()).unwrap_or_default()
}
