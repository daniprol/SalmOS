//! The code of a build, while the person looks at it: all of it, or one file.

use os_core::{Command, DiffLine, Message};
use serde::{Deserialize, Serialize};

use super::Builds;

#[derive(Default, Serialize)]
pub struct Code {
    pub build: String,
    /// The name of the file on the screen. Without one, that is everything that is new.
    pub file: Option<String>,
    /// `None` until the OS has answered. Not for `state_json`, because it is long.
    #[serde(skip)]
    pub text: Option<CodeText>,
}

/// The fields of `build_read`.
#[derive(Deserialize)]
pub struct CodeText {
    pub version: u64,
    /// Also the tests and the practice files.
    pub files: Vec<CodeFile>,
    /// Compared with the app that it replaces.
    pub lines: Vec<DiffLine>,
}

#[derive(Deserialize)]
pub struct CodeFile {
    pub name: String,
    pub text: String,
}

impl Code {
    /// The file on the screen. `None` also when a new version doesn't have it any more.
    pub fn shown(&self) -> Option<&CodeFile> {
        let mut files = self.text.iter().flat_map(|text| &text.files);
        files.find(|file| Some(&file.name) == self.file.as_ref())
    }
}

impl Builds {
    pub(super) fn open_code(&mut self, build: String, file: Option<String>) -> Option<Command> {
        self.model.code = Some(Code { build: build.clone(), file, text: None });
        Some(Command::ReadBuild { build })
    }

    /// A message while the code is on the screen, or the code itself.
    pub(super) fn read(&mut self, msg: &Message) -> Option<Command> {
        let code = self.model.code.as_mut()?;
        match msg.msg_type.as_str() {
            "build_read" if msg.text("build") == Some(&code.build) => {
                code.text = serde_json::from_value(msg.payload.clone()).ok();
            }
            "back" => self.model.code = None,
            "reload" => return Some(Command::ReadBuild { build: code.build.clone() }),
            // The first row is everything that is new.
            "file" => {
                let files = code.text.iter().flat_map(|text| &text.files);
                let row = msg.index("index").and_then(|index| index.checked_sub(1));
                let file = row.and_then(|row| files.into_iter().nth(row));
                code.file = file.map(|file| file.name.clone());
            }
            _ => {}
        }
        None
    }
}
