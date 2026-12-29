//! An app, a skill or a theme from a file or a link: the person chooses it, sees what it may do or what it looks
//! like, and only then adds it.

use os_core::package::ENDING;
use os_core::skill::{SKILL_FILE, SkillHead};
use os_core::{
    Actor, App, Command, IconName, May, Message, OsError, Package, PackageKind, PackageSource,
    PackedFile, Source, tr,
};
use serde::Serialize;
use serde_json::{Value, json};

use super::Model;
use crate::apps::widgets::{browse, dismiss_error, send};
use crate::desktop::{PackedSpace, count_files, may_of_all, programs_in};
use crate::drawer::{limited, read};
use crate::lua::load;
use crate::lua::pin::pin;
use crate::reviews::{code_id, skill_code};
use crate::wasm::look;
use crate::wasm::packages::program_in;

const LUA: &str = ".lua";
/// Every theme has a line with this word, and other JSON files rarely do.
const IN_THEMES: &str = "\"like\"";
/// What to look for in the workspace, and the ending of the files with it.
const LOOK_FOR: [(&str, &str); 5] = [
    (ENDING, ENDING),
    (LUA, LUA),
    (IN_THEMES, ".json"),
    (SKILL_FILE, SKILL_FILE),
    (SKILL_ENDING, SKILL_ENDING),
];
/// An archive with a skill, as other programs write it.
pub const SKILL_ENDING: &str = ".skill";

#[derive(Default, Serialize)]
pub struct Importing {
    /// The person chooses a file, and did not write an address.
    pub from_files: bool,
    /// The apps and themes in the workspace. `None` until the OS has looked.
    pub files: Option<Vec<String>>,
    pub chosen: Option<Chosen>,
    pub app: Option<Candidate>,
    pub shows_code: bool,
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
    /// Empty for a compiled app.
    pub code: String,
    pub is_compiled: bool,
    /// Which code it is, see [`os_core::Review::code`]. Empty when nobody can read it.
    pub code_id: String,
    pub icon: IconName,
    #[serde(skip)]
    pub package: Package,
    #[serde(skip)]
    pub source: PackageSource,
    /// Or why it is nothing that can be added.
    #[serde(skip)]
    pub about: Result<About, String>,
    /// It is for a later SalmOS, so nobody can say more about it here.
    #[serde(skip)]
    pub needs_newer: bool,
}

pub enum About {
    /// Its title, and what it may do.
    App(String, May),
    /// What it says about itself.
    Skill(SkillHead),
    /// The id for a preview, and the name.
    Theme(String, String),
    /// The titles of its windows, how many files it has, and what those of its apps may do that don't come
    /// with SalmOS.
    Space { windows: Vec<String>, files: usize, may: Option<May> },
}

impl Importing {
    /// Whether the page is about a skill, or about a folder where one should be.
    pub fn is_skill(&self) -> bool {
        self.app.as_ref().is_some_and(|app| matches!(app.about, Ok(About::Skill(_))))
    }
}

fn is_skill(path: &str) -> bool {
    path.ends_with(SKILL_FILE) || path.ends_with(SKILL_ENDING)
}

/// What only the OS says.
pub fn is_answer(msg_type: &str) -> bool {
    matches!(
        msg_type,
        "files_found"
            | "file_read"
            | "package_read"
            | "package_given"
            | "theme_read"
            | "app_checked"
            | "effect_failed"
    )
}

impl Model {
    /// Opens the page of an app: `address` is `owner/repo` or a link. Only for a click or a key of the
    /// person, see [`Model::import`].
    pub fn look_at(&mut self, address: &str) -> Vec<Command> {
        let mut importing = Importing::default();
        importing.choose(Some(Chosen::Link(address.into())));
        (self.importing, self.sharing) = (Some(importing), None);
        // The last link may have been a wrong one.
        let forget = dismiss_error();
        vec![forget, Command::ReadPackage { address: address.into() }]
    }

    /// Opens the page of a skill in a folder or an archive of this computer.
    pub fn look_at_folder(&mut self, path: &str) -> Vec<Command> {
        let mut commands = self.look_at(path);
        commands.pop();
        commands.push(Command::ReadFolder { path: path.into() });
        commands
    }

    /// What is on the screen is what gets added. So only the person chooses, and only the OS
    /// says what is in it: another app could otherwise change it just before the click.
    pub fn import(&mut self, msg: &Message) -> Vec<Command> {
        let is_right = if is_answer(&msg.msg_type) {
            msg.actor == Actor::System
        } else {
            msg.actor.is_owner()
        };
        if !is_right {
            return Vec::new();
        }
        if msg.msg_type == "import" {
            self.importing = Some(Importing { from_files: true, ..Importing::default() });
            let look = |(words, _): (&str, _)| Command::FindFiles {
                path: ".".into(),
                words: words.into(),
                every_line: false,
            };
            return LOOK_FOR.into_iter().map(look).collect();
        }
        if msg.msg_type == "look_at_file" {
            let path = msg.text("path").unwrap_or_default().to_string();
            if is_skill(&path) {
                return self.look_at_folder(&path);
            }
            let mut importing = Importing::default();
            importing.choose(Some(Chosen::File(path.clone())));
            (self.importing, self.sharing) = (Some(importing), None);
            return vec![Command::ReadFile { path, lines: None }];
        }
        // Somebody sent it, see `os.look_at_gift`.
        if msg.msg_type == "package_given" {
            let part = |name: &str| msg.payload[name].clone();
            let Ok(source) = serde_json::from_value(part("source")) else { return Vec::new() };
            let package = serde_json::from_value::<Package>(part("package"));
            let mut importing = Importing::default();
            let commands =
                importing.show(package.map_err(OsError::from).and_then(Package::checked), source);
            (self.importing, self.sharing) = (Some(importing), None);
            return commands;
        }
        let Some(importing) = &mut self.importing else { return Vec::new() };
        match msg.msg_type.as_str() {
            // From an app out of the list of files, it goes back to the list.
            "back" if importing.from_files && importing.chosen.is_some() => importing.choose(None),
            "back" => self.importing = None,
            "get" => {
                let Some(get) = importing.get() else { return Vec::new() };
                self.expects_app = matches!(importing.about(), Some(About::App(..)));
                self.importing = None;
                return vec![get];
            }
            // The window shows the error, and the person can correct the address.
            "effect_failed" if importing.app.is_none() => match importing.chosen.take() {
                Some(Chosen::Link(address)) => (self.importing, self.words) = (None, address),
                _ if importing.from_files => {}
                _ => self.importing = None,
            },
            _ => return importing.change(msg),
        }
        Vec::new()
    }
}

impl Importing {
    fn change(&mut self, msg: &Message) -> Vec<Command> {
        match msg.msg_type.as_str() {
            "files_found" => {
                let searched = LOOK_FOR.iter().find(|(words, _)| msg.text("words") == Some(words));
                let ending = searched.map_or(ENDING, |(_, ending)| ending);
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
                if let Some(path) = path.clone().filter(|path| is_skill(path)) {
                    self.choose(Some(Chosen::Link(path.clone())));
                    return vec![Command::ReadFolder { path }];
                }
                self.choose(path.clone().map(Chosen::File));
                return path
                    .map(|path| Command::ReadFile { path, lines: None })
                    .into_iter()
                    .collect();
            }
            "code" => self.shows_code = !self.shows_code,
            "try" => {
                let app =
                    self.app.as_ref().filter(|_| matches!(self.about(), Some(About::App(..))));
                return app.map(|app| send("os.try_app", app.payload())).into_iter().collect();
            }
            "source" => {
                let source = self.app.as_ref().map(|app| &app.source);
                let page = source.and_then(PackageSource::page);
                return page.map(|page| browse(&page)).into_iter().collect();
            }
            "file_read" => {
                let path = msg.text("path").unwrap_or_default().to_string();
                if self.chosen == Some(Chosen::File(path.clone())) {
                    let content = msg.text("content").unwrap_or_default();
                    return self
                        .show(Package::of_file(&path, content), PackageSource::File { path });
                }
            }
            "package_read" => {
                let address = msg.text("address").unwrap_or_default().to_string();
                let source = serde_json::from_value(msg.payload["source"].clone());
                if let (true, Ok(source)) = (self.chosen == Some(Chosen::Link(address)), source) {
                    let package = serde_json::from_value(msg.payload["package"].clone());
                    return self.show(package.map_err(OsError::from), source);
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
            _ => {}
        }
        Vec::new()
    }

    fn choose(&mut self, chosen: Option<Chosen>) {
        (self.chosen, self.app, self.foreign) = (chosen, None, Vec::new());
        self.shows_code = false;
    }

    fn show(&mut self, package: Result<Package, OsError>, source: PackageSource) -> Vec<Command> {
        self.foreign = vec![source.mark()];
        let app = self.app.insert(Candidate::new(package, source));
        if app.package.kind == PackageKind::Theme && app.about.is_err() {
            // Only the OS can tell what is in it.
            return vec![Command::ReadTheme { source: app.code.clone() }];
        }
        Vec::new()
    }

    /// What there is to add.
    pub fn about(&self) -> Option<&About> {
        self.app.as_ref()?.about.as_ref().ok()
    }

    /// The message that keeps the app or the theme, if there is one.
    fn get(&self) -> Option<Command> {
        let app = self.app.as_ref()?;
        Some(match self.about()? {
            About::App(..) => send("os.import_app", app.payload()),
            About::Space { .. } => send("os.open_space", app.payload()),
            About::Theme(..) => send("os.import_theme", json!({ "source": app.code })),
            // The drawer does that itself.
            About::Skill(_) => return None,
        })
    }
}

impl Candidate {
    /// For the OS: the package that the person sees, and where it is from.
    pub fn payload(&self) -> Value {
        json!({ "package": self.package, "source": self.source })
    }

    /// Starts the app in its sandbox, where it can do nothing but describe itself. An app can say
    /// something else each time, so from here on it is limited to what it says now.
    pub fn new(package: Result<Package, OsError>, source: PackageSource) -> Self {
        let (mut package, problem) = match package {
            Ok(package) => {
                let problem = package.fits().err();
                (package, problem)
            }
            Err(error) => (Package::default(), Some(error)),
        };
        let needs_newer = matches!(problem, Some(OsError::NeedsNewer(_)));
        let mut icon = IconName::File;
        let mut code = package.code().unwrap_or_default().to_string();
        let mut is_compiled = false;
        let about = match (package.kind, problem) {
            (_, Some(problem)) => Err(problem.to_string()),
            (PackageKind::Theme, None) => Err(String::new()),
            (PackageKind::App, None) => {
                let program = program_in(&package);
                is_compiled = program.is_some();
                let app: Result<Box<dyn App>, OsError> = match program {
                    Some(program) => program
                        .and_then(|program| look(&package.name, &program))
                        .map(|app| Box::new(app) as _),
                    None => load(&package.name, &code).map(|app| Box::new(app) as _),
                };
                app.map_err(|error| error.to_string()).map(|app| {
                    icon = app.icon();
                    let may = limited(&package, May::of(app.as_ref()));
                    if is_compiled {
                        package.may = may.clone();
                    } else {
                        let (head, rest) = read(&code);
                        code = head.above(&pin(rest, &may));
                        let file = PackedFile::Text(code.clone());
                        package.files.insert(package.entry.clone(), file);
                    }
                    About::App(app.title().into(), may)
                })
            }
            (PackageKind::Space, None) => {
                icon = IconName::Globe;
                about_space(&package).map_err(|error| error.to_string())
            }
            (PackageKind::Skill, None) => {
                icon = IconName::Skill;
                let head = SkillHead::read(&code).map(|(head, _)| About::Skill(head));
                head.map_err(|error| error.to_string())
            }
            (PackageKind::Settings, None) => Err(tr(
                "these are settings from another computer. Open Settings, page About, to use them",
            )
            .into()),
        };
        let code_id = match &about {
            Ok(About::App(_, may)) => code_id(&code, may),
            Ok(About::Skill(_)) => skill_code(&package).1,
            _ => String::new(),
        };
        Candidate { code, is_compiled, code_id, icon, package, source, about, needs_newer }
    }
}

/// Starts the apps in their sandbox, where they can do nothing but describe themselves.
fn about_space(package: &Package) -> Result<About, OsError> {
    let packed = PackedSpace::of(package)?;
    let codes = packed.windows.iter().filter_map(|window| window.saved.source.as_ref());
    let mays = codes.filter_map(|code| load("app", read(code).1).ok().map(|app| May::of(&app)));
    let programs = programs_in(package).filter_map(|bytes| look("app", &bytes.ok()?).ok());
    let mays: Vec<May> = mays.chain(programs.map(|app| May::of(&app))).collect();
    Ok(About::Space {
        may: (!mays.is_empty()).then(|| may_of_all(mays)),
        windows: packed.windows.into_iter().map(|window| window.title).collect(),
        files: count_files(package),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_with_settings_says_where_to_use_it() {
        let package = Package { kind: PackageKind::Settings, ..Package::default() };
        let source = PackageSource::File { path: "settings.salmos".into() };
        let problem = Candidate::new(Ok(package), source).about.err().unwrap();
        assert!(problem.contains("Open Settings, page About"), "{problem}");
    }
}
