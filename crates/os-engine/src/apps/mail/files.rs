//! Files of the workspace for a letter that the person writes.

use os_core::{Command, MailAction, Message};
use serde_json::Value;

use super::model::{Model, mail};

/// How many files are offered.
const MAX_FOUND: usize = 50;

/// Choosing a file of the workspace.
#[derive(Default)]
pub struct FilePicker {
    pub words: String,
    pub paths: Vec<String>,
    /// The words that `paths` are for.
    pub answered: String,
}

impl Model {
    /// The person chose a file for the letter on the screen.
    pub fn attach(&mut self, path: &str) -> Vec<Command> {
        let Some(writing) = self.writing() else { return Vec::new() };
        (writing.files, writing.is_untouched) = (None, false);
        match writing.draft.id {
            0 => {
                writing.waits = Some(path.into());
                writing.save()
            }
            draft => vec![mail(MailAction::AttachFile { draft, path: path.into() })],
        }
    }

    /// The same for an agent. What follows from a save has the rights of whoever caused it, so the file of
    /// an agent must not wait for a save of the person.
    pub fn attach_for_agent(&mut self, path: &str) -> Result<Vec<Command>, String> {
        let writing = self.writing().ok_or("no letter is open for writing")?;
        let is_ready = writing.on_way.is_none() && !writing.draft.account.is_empty();
        if writing.draft.id == 0 && !is_ready {
            return Err("the letter is being saved for the first time. Try again".into());
        }
        Ok(self.attach(path))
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
