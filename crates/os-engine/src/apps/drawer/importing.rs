//! An app from a file: the person chooses the file, sees the code and what it may do, and only then
//! puts it in the drawer.

use os_core::{Actor, Capability, Command, Message};
use serde::Serialize;
use serde_json::{Value, json};

use super::Model;
use crate::apps::widgets::send;
use crate::lua::load;

const ENDING: &str = ".lua";

#[derive(Default, Serialize)]
pub struct Importing {
    /// The Lua files in the workspace. `None` until the OS has looked.
    pub files: Option<Vec<String>>,
    pub path: Option<String>,
    pub app: Option<Candidate>,
}

/// What is in the chosen file.
#[derive(Serialize)]
pub struct Candidate {
    pub code: String,
    /// The title of the app and what it may do, or why it is no app.
    #[serde(skip)]
    pub about: Result<(String, Vec<Capability>), String>,
}

impl Model {
    /// What is on the screen is what gets added. So only the person chooses a file, and only the OS
    /// says what is in it: another app could otherwise change it just before the click.
    pub fn import(&mut self, msg: &Message) -> Vec<Command> {
        let is_answer = matches!(msg.msg_type.as_str(), "files_found" | "file_read");
        if msg.actor != (if is_answer { Actor::System } else { Actor::Human }) {
            return Vec::new();
        }
        if msg.msg_type == "import" {
            let starts = self.importing.is_none();
            self.importing = starts.then(Importing::default);
            let look = Command::FindFiles { path: ".".into(), words: ENDING.into() };
            return starts.then_some(look).into_iter().collect();
        }
        let Some(importing) = &mut self.importing else { return Vec::new() };
        match msg.msg_type.as_str() {
            "files_found" => {
                let found = msg.payload["found"].as_array().into_iter().flatten();
                let paths = found.filter_map(|file| file["path"].as_str());
                let mut paths: Vec<_> =
                    paths.filter(|path| path.ends_with(ENDING)).map(String::from).collect();
                paths.sort();
                importing.files = Some(paths);
            }
            "file" => {
                let files = importing.files.iter().flatten();
                let path = msg.index("index").and_then(|index| files.into_iter().nth(index));
                (importing.path, importing.app) = (path.cloned(), None);
                let path = importing.path.clone();
                return path.map(|path| Command::ReadFile { path }).into_iter().collect();
            }
            "file_read" if msg.text("path") == importing.path.as_deref() => {
                let code = msg.text("content").unwrap_or_default().to_string();
                importing.app = Some(Candidate { about: look_at(&code), code });
            }
            "add" => {
                let chosen = importing.path.as_ref().zip(importing.app.as_ref());
                let Some((path, app)) = chosen.filter(|(_, app)| app.about.is_ok()) else {
                    return Vec::new();
                };
                let payload = import_payload(path, &app.code);
                (self.importing, self.expects_app) = (None, true);
                return vec![send("os.import_app", payload)];
            }
            _ => {}
        }
        Vec::new()
    }
}

/// Starts the app in its sandbox, where it can do nothing but describe itself.
fn look_at(code: &str) -> Result<(String, Vec<Capability>), String> {
    let app = load("app", code).map_err(|error| error.to_string())?;
    let app: &dyn os_core::App = &app;
    Ok((app.title().into(), app.capabilities()))
}

fn import_payload(path: &str, code: &str) -> Value {
    let name = path.rsplit('/').next().unwrap_or(path).trim_end_matches(ENDING);
    json!({ "name": name, "source": code })
}
