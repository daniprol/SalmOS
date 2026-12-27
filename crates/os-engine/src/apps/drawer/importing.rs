//! An app or a theme from a file or a link: the person chooses it, sees what it may do or what it looks
//! like, and only then adds it.

use os_core::{Actor, Command, May, Message, Source};
use serde::Serialize;
use serde_json::json;

use super::Model;
use crate::apps::widgets::send;
use crate::drawer::read;
use crate::lua::load;
use crate::lua::pin::pin;

const ENDING: &str = ".lua";
/// Every theme has a line with this word, and other JSON files rarely do.
const IN_THEMES: &str = "\"like\"";

#[derive(Default, Serialize)]
pub struct Importing {
    /// The Lua files and themes in the workspace. `None` until the OS has looked.
    pub files: Option<Vec<String>>,
    /// What is in the field for a link.
    pub link: String,
    pub chosen: Option<Chosen>,
    pub app: Option<Candidate>,
    /// Where `app` is from. The OS reads this too: until the person decides, somebody else's words are
    /// in the window.
    pub foreign: Vec<Source>,
}

/// What the person wants to look at. An answer about anything else comes too late.
#[derive(Clone, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Chosen {
    File(String),
    Link(String),
}

/// What is in the chosen file, or behind the link.
#[derive(Serialize)]
pub struct Candidate {
    pub code: String,
    /// Or why it is nothing that can be added.
    #[serde(skip)]
    pub about: Result<About, String>,
}

pub enum About {
    /// Its title, and what it may do.
    App(String, May),
    /// The id for a preview, and the name.
    Theme(String, String),
}

/// What only the OS says.
pub fn is_answer(msg_type: &str) -> bool {
    matches!(msg_type, "files_found" | "file_read" | "link_read" | "theme_read" | "effect_failed")
}

impl Model {
    /// What is on the screen is what gets added. So only the person chooses, and only the OS
    /// says what is in it: another app could otherwise change it just before the click.
    pub fn import(&mut self, msg: &Message) -> Vec<Command> {
        let is_right = match is_answer(&msg.msg_type) {
            true => msg.actor == Actor::System,
            false => msg.actor.is_owner(),
        };
        if !is_right {
            return Vec::new();
        }
        if msg.msg_type == "import" {
            let starts = self.importing.is_none();
            if !starts && msg.payload["open"] == true {
                return Vec::new();
            }
            self.importing = starts.then(Importing::default);
            let words = [ENDING, IN_THEMES].into_iter().filter(|_| starts);
            let look = |words: &str| Command::FindFiles { path: ".".into(), words: words.into() };
            return words.map(look).collect();
        }
        let Some(importing) = &mut self.importing else { return Vec::new() };
        if msg.msg_type == "add" {
            let Some(add) = importing.add() else { return Vec::new() };
            self.expects_app = matches!(importing.about(), Some(About::App(..)));
            self.importing = None;
            return vec![add];
        }
        importing.change(msg)
    }
}

impl Importing {
    fn change(&mut self, msg: &Message) -> Vec<Command> {
        let content = msg.text("content").unwrap_or_default();
        match msg.msg_type.as_str() {
            "files_found" => {
                let ending = if msg.text("words") == Some(ENDING) { ENDING } else { ".json" };
                let found = msg.payload["found"].as_array().into_iter().flatten();
                let paths = found.filter_map(|file| file["path"].as_str());
                let files = self.files.get_or_insert_default();
                files.extend(paths.filter(|path| path.ends_with(ending)).map(String::from));
                files.sort();
            }
            "file" => {
                let files = self.files.iter().flatten();
                let path = msg.index("index").and_then(|index| files.into_iter().nth(index));
                let path = path.cloned();
                self.choose(path.clone().map(Chosen::File));
                return path.map(|path| Command::ReadFile { path }).into_iter().collect();
            }
            "link" => {
                self.link = msg.text("value").unwrap_or_default().into();
                let address = self.link.trim().to_string();
                if msg.payload.get("submit").is_some() && !address.is_empty() {
                    self.choose(Some(Chosen::Link(address.clone())));
                    // The last link may have been a wrong one.
                    let forget = send("os.dismiss_error", json!({}));
                    return vec![forget, Command::ReadLink { address }];
                }
            }
            "file_read" => {
                let path = msg.text("path").unwrap_or_default().to_string();
                if self.chosen == Some(Chosen::File(path.clone())) {
                    return self.show(content, Source::File { path });
                }
            }
            "link_read" => {
                let address = msg.text("address").unwrap_or_default().to_string();
                if self.chosen == Some(Chosen::Link(address)) {
                    let site = msg.text("site").unwrap_or_default().into();
                    return self.show(content, Source::Page { site });
                }
            }
            "theme_read" => {
                let source = msg.text("source").unwrap_or_default();
                if let Some(app) = self.app.as_mut().filter(|app| app.code == source) {
                    let field = |name: &str| msg.text(name).map(String::from);
                    app.about = match field("id").zip(field("name")) {
                        Some((id, name)) => Ok(About::Theme(id, name)),
                        None => Err(field("problem").unwrap_or_default()),
                    };
                }
            }
            // The window shows the error.
            "effect_failed" if self.app.is_none() => self.chosen = None,
            _ => {}
        }
        Vec::new()
    }

    fn choose(&mut self, chosen: Option<Chosen>) {
        (self.chosen, self.app, self.foreign) = (chosen, None, Vec::new());
    }

    fn show(&mut self, content: &str, from: Source) -> Vec<Command> {
        self.foreign = vec![from];
        // A theme is JSON. Only the OS can tell what is in it.
        if content.trim_start_matches('\u{feff}').trim_start().starts_with('{') {
            let source: String = content.trim_start_matches('\u{feff}').into();
            self.app = Some(Candidate { code: source.clone(), about: Err(String::new()) });
            return vec![Command::ReadTheme { source }];
        }
        self.app = Some(Candidate::new(content));
        Vec::new()
    }

    /// What there is to add.
    pub fn about(&self) -> Option<&About> {
        self.app.as_ref()?.about.as_ref().ok()
    }

    /// The message that adds the app or the theme, if there is one.
    fn add(&self) -> Option<Command> {
        let app = self.app.as_ref()?;
        let title = match self.about()? {
            About::App(title, _) => title,
            About::Theme(..) => {
                return Some(send("os.import_theme", json!({ "source": app.code })));
            }
        };
        let name = match self.chosen.as_ref()? {
            Chosen::File(path) => path.rsplit('/').next().unwrap_or(path).trim_end_matches(ENDING),
            // The end of a link often says nothing, such as `raw`.
            Chosen::Link(_) => title,
        };
        let payload = json!({ "name": name, "source": app.code, "foreign": self.foreign });
        Some(send("os.import_app", payload))
    }
}

impl Candidate {
    /// Starts the app in its sandbox, where it can do nothing but describe itself. An app can say
    /// something else each time, so from here on it is limited to what it says now.
    fn new(content: &str) -> Self {
        let (tags, code) = read(content.trim_start_matches('\u{feff}'));
        match load("app", code) {
            Ok(app) => {
                let may = May::of(&app);
                let code = crate::drawer::with_tags(&tags, &pin(code, &may));
                Candidate { code, about: Ok(About::App(os_core::App::title(&app).into(), may)) }
            }
            Err(error) => Candidate { code: content.into(), about: Err(error.to_string()) },
        }
    }
}
