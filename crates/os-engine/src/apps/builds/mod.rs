//! Builds: the apps that an agent makes in the background. The person looks at them, tries them,
//! asks for changes, and installs those that they like.
//!
//! The app only asks. The OS does the work, and tells what is there through `observe`. Whatever it
//! asks for starts with a click of the person at this computer: see [`Builds::change`].

mod code;
mod view;

use os_core::{
    Actor, App, AppInfo, AppState, Build, BuildState, Capability, Command, Message, OsError,
    SystemInfo, UiNode,
};
use serde::Serialize;
use serde_json::{Value, json};

use super::widgets::send;
use super::{BUILDS_ID, patches_only};
use crate::lua::LuaHooks;
use code::Code;

const GO_ON: &str = "Go on";
const CHANGED: &str = "The app has just changed, so nothing was installed. Look at it once more.";
const MESSAGES: [&str; 16] = [
    "pick",
    "show",
    "try",
    "open",
    "code",
    "part",
    "file",
    "reload",
    "back",
    "change",
    "go_on",
    "stop",
    "install",
    "remove",
    "confirm",
    "build_read",
];

#[derive(Default)]
pub struct Builds {
    model: Model,
    builds: Vec<Build>,
    /// The apps in the drawer.
    saved: Vec<AppInfo>,
    has_agent: bool,
    is_paused: bool,
    hooks: LuaHooks,
}

#[derive(Default, Serialize)]
struct Model {
    /// The id of the chosen build. It stays the same when another one moves to the top of the list,
    /// so that a click never hits something else.
    picked: Option<String>,
    /// What the person has to confirm. It is shown instead of the build.
    question: Option<Question>,
    /// While the person looks at the code, it is shown instead of everything else.
    code: Option<Code>,
    /// The change that the person is typing, and the id of the build that it is for.
    draft: Option<(String, String)>,
    /// What happened without the person.
    news: String,
}

#[derive(Clone, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
enum Question {
    /// The version is the one that the question is about. No other one gets installed.
    Install {
        build: String,
        version: u64,
    },
    Remove {
        build: String,
    },
}

impl App for Builds {
    fn id(&self) -> &str {
        BUILDS_ID
    }

    fn title(&self) -> &str {
        "Builds"
    }

    /// With the builds, but without their code.
    fn state_json(&self) -> Value {
        let mut state = json!(self.model);
        state["builds"] = json!(self.builds);
        state
    }

    fn available_messages(&self) -> Vec<String> {
        self.hooks.messages(&MESSAGES, &self.view())
    }

    fn update(&mut self, msg: Message) -> Vec<Command> {
        let replaced = self.hooks.update(&self.state_json(), &msg);
        replaced.unwrap_or_else(|| self.change(&msg).into_iter().collect())
    }

    fn view(&self) -> UiNode {
        self.hooks.view(&self.state_json(), self.default_view())
    }

    fn apply_lua_patch(&mut self, lua_code: &str) -> Result<(), OsError> {
        self.hooks.apply(lua_code, &self.state_json(), &self.default_view())
    }

    fn snapshot(&self) -> AppState {
        patches_only(&self.hooks)
    }

    fn restore(&mut self, state: &AppState) -> Result<(), OsError> {
        self.hooks.restore(&state.patches)
    }

    fn capabilities(&self) -> Vec<Capability> {
        vec![Capability::Desktop]
    }

    fn observe(&mut self, system: &SystemInfo) {
        self.builds.clone_from(&system.builds);
        self.saved = system.saved_apps.iter().map(|app| app.info.clone()).collect();
        self.has_agent = system.agent.is_some();
        self.is_paused = system.work.paused.is_some();
        self.follow();
    }
}

impl Builds {
    /// What is on the screen is what gets installed. So only the person at this computer chooses
    /// something here, and only the OS says what the code is: anybody else could otherwise change
    /// the window just before the click.
    fn change(&mut self, msg: &Message) -> Option<Command> {
        let is_answer = msg.msg_type == "build_read";
        if msg.actor != (if is_answer { Actor::System } else { Actor::Human }) {
            return None;
        }
        // For whatever opens this window to show a certain build.
        if msg.msg_type == "show" {
            let picked = Some(self.find(msg.text("build")?)?.id.clone());
            self.model = Model { picked, draft: self.model.draft.take(), ..Model::default() };
            return None;
        }
        if is_answer || self.model.code.is_some() {
            return self.read(msg);
        }
        self.model.news.clear();
        let index = msg.index("index");
        match msg.msg_type.as_str() {
            "pick" => {
                let build = index.and_then(|index| self.builds.get(index))?;
                (self.model.picked, self.model.question) = (Some(build.id.clone()), None);
                return None;
            }
            "confirm" => return self.confirm(),
            "back" => self.model.question = None,
            _ => {}
        }
        let build = self.selected()?;
        let id = build.id.clone();
        match msg.msg_type.as_str() {
            "try" if can_try(build) => return Some(send("os.try_build", json!({ "build": id }))),
            "open" => {
                let BuildState::Installed { app } = &build.state else { return None };
                return Some(send("os.open", json!({ "app": app, "reuse": true })));
            }
            "code" if has_code(build) => return self.open_code(id, None),
            "part" if has_code(build) => {
                let part = index.and_then(|index| build.parts.get(index))?;
                let written = (part.lines > 0).then(|| part.name.clone())?;
                return self.open_code(id, Some(written));
            }
            "change" if self.can_change(build) => {
                let words = msg.text("value").unwrap_or_default().to_string();
                if msg.payload.get("submit").is_none() {
                    self.model.draft = Some((id, words));
                } else if !words.trim().is_empty() {
                    self.model.draft = None;
                    return Some(ask_for(&id, words.trim()));
                }
            }
            "go_on" if self.can_change(build) && is_stopped(build) => {
                return Some(ask_for(&id, GO_ON));
            }
            "stop" if build.state == BuildState::Working => {
                return Some(send("os.cancel", json!({ "id": build.run.clone()? })));
            }
            "install" if build.state == BuildState::Ready => {
                let version = build.version;
                self.model.question = Some(Question::Install { build: id, version });
            }
            "remove" if can_remove(build) => {
                self.model.question = Some(Question::Remove { build: id });
            }
            _ => {}
        }
        None
    }

    /// The person said yes to the question on the screen.
    fn confirm(&mut self) -> Option<Command> {
        Some(match self.model.question.take()? {
            Question::Install { build, version } => {
                send("os.install_build", json!({ "build": build, "version": version }))
            }
            Question::Remove { build } => send("os.remove_build", json!({ "build": build })),
        })
    }

    /// The builds are different now. A question about something that is no longer so goes away.
    fn follow(&mut self) {
        if self.selected().is_none() {
            self.model.picked = self.builds.first().map(|build| build.id.clone());
        }
        let still_right = match &self.model.question {
            None => true,
            Some(Question::Install { build, version }) => self
                .find(build)
                .is_some_and(|it| it.version == *version && it.state == BuildState::Ready),
            Some(Question::Remove { build }) => self.find(build).is_some_and(can_remove),
        };
        if !still_right && let Some(Question::Install { .. }) = self.model.question.take() {
            self.model.news = CHANGED.into();
        }
        let is_gone = |code: &mut Code| self.builds.iter().all(|build| build.id != code.build);
        self.model.code.take_if(is_gone);
    }

    fn find(&self, id: &str) -> Option<&Build> {
        self.builds.iter().find(|build| build.id == id)
    }

    fn selected(&self) -> Option<&Build> {
        self.find(self.model.picked.as_ref()?)
    }

    fn can_change(&self, build: &Build) -> bool {
        self.has_agent && build.state != BuildState::Working
    }
}

fn ask_for(build: &str, prompt: &str) -> Command {
    send("os.change_build", json!({ "build": build, "prompt": prompt }))
}

fn has_code(build: &Build) -> bool {
    build.parts.iter().any(|part| part.lines > 0)
}

/// An installed app opens for real instead.
fn can_try(build: &Build) -> bool {
    has_code(build) && !matches!(build.state, BuildState::Installed { .. })
}

fn can_remove(build: &Build) -> bool {
    build.state != BuildState::Working
}

fn is_stopped(build: &Build) -> bool {
    matches!(build.state, BuildState::Stopped { .. })
}
