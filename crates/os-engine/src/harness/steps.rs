//! Tool calls in the words of people: `Reading a.txt` while it happens, `Read a.txt` afterwards.

use os_core::agent::FsOp;
use os_core::{StepKind, ToolCall};

use super::cut_line;
use crate::builds::build_of;
use crate::desktop::DESKTOP_ID;
use crate::runtime::Runtime;

const MAX_COMMAND: usize = 40;
/// Before what an agent changed or sent at an outside service.
pub(super) const USED: &str = "Used";

/// What a tool call is, for the list of steps.
pub(super) struct Words {
    pub kind: StepKind,
    /// `Reading`, and `Read`.
    verbs: (&'static str, &'static str),
    /// `a.txt`.
    what: String,
}

impl Words {
    fn new(kind: StepKind, doing: &'static str, did: &'static str, what: String) -> Self {
        Words { kind, verbs: (doing, did), what }
    }

    pub fn doing(&self) -> String {
        format!("{} {}", self.verbs.0, self.what).trim_end().into()
    }

    pub fn did(&self) -> String {
        format!("{} {}", self.verbs.1, self.what).trim_end().into()
    }
}

impl Runtime {
    pub(super) fn in_words(&self, call: &ToolCall) -> Words {
        let title = |window_id: &str| self.title_or_id(window_id);
        match call {
            ToolCall::InspectUi { window_id } => {
                let window_id = window_id.as_deref().unwrap_or(DESKTOP_ID);
                Words::new(StepKind::Look, "Looking at", "Looked at", title(window_id))
            }
            ToolCall::SendMessage { window_id, msg_type, payload } => match msg_type.as_str() {
                "os.open" => {
                    let app = payload["app"].as_str().unwrap_or_default();
                    let known = self.registry.infos().into_iter().find(|info| info.id == app);
                    let app = known.map_or(app.into(), |info| info.title);
                    Words::new(StepKind::Use, "Opening", "Opened", app)
                }
                "os.theme" => Words::new(StepKind::Use, "Changing", "Changed", "the theme".into()),
                "os.close" => Words::new(StepKind::Use, "Closing", "Closed", title(window_id)),
                name if name.starts_with("os.") => {
                    Words::new(StepKind::Use, "Arranging", "Arranged", title(window_id))
                }
                _ => Words::new(StepKind::Use, "Using", "Used", title(window_id)),
            },
            ToolCall::PatchWindow { window_id, new_window: true, .. } => {
                let what = format!("the app {}", title(window_id));
                Words::new(StepKind::Make, "Making", "Made", what)
            }
            ToolCall::PatchWindow { window_id, .. } => {
                Words::new(StepKind::Make, "Changing", "Changed", title(window_id))
            }
            ToolCall::FsOps { op, path, .. } => match op {
                FsOp::List => {
                    let what = if path == "." { "your folder" } else { path };
                    Words::new(StepKind::Look, "Looking into", "Looked into", what.into())
                }
                FsOp::Read => Words::new(StepKind::Look, "Reading", "Read", path.clone()),
                FsOp::Write => Words::new(StepKind::File, "Writing", "Wrote", path.clone()),
                FsOp::Edit => Words::new(StepKind::File, "Changing", "Changed", path.clone()),
                FsOp::Delete => Words::new(StepKind::File, "Deleting", "Deleted", path.clone()),
            },
            ToolCall::RunCommand { command, .. } => {
                let what = cut_line(command, MAX_COMMAND);
                Words::new(StepKind::Command, "Running", "Ran", what)
            }
            ToolCall::ScheduleEvent { window_id, .. } => {
                let what = format!("a timer for {}", title(window_id));
                Words::new(StepKind::Use, "Setting", "Set", what)
            }
            ToolCall::UseService { name, .. } => match self.links.words(name) {
                Some((what, true)) => Words::new(StepKind::Look, "Reading from", "Read from", what),
                Some((what, false)) => Words::new(StepKind::Send, "Using", USED, what),
                None => Words::new(StepKind::Look, "Looking for", "Looked for", name.clone()),
            },
            ToolCall::StartBuild { name, .. } => {
                Words::new(StepKind::Make, "Starting to build", "Started to build", name.clone())
            }
            ToolCall::CheckApp {} => {
                Words::new(StepKind::Use, "Testing", "Tested", "the app".into())
            }
            ToolCall::Plan { .. } => {
                Words::new(StepKind::Plan, "Planning", "Made a plan", String::new())
            }
            ToolCall::StartAgents { agents } => {
                let names: Vec<&str> = agents.iter().map(|helper| helper.name.trim()).collect();
                Words::new(StepKind::Agents, "Working with", "Worked with", names.join(", "))
            }
            ToolCall::Reply { .. } => {
                Words::new(StepKind::Say, "Answering", "Answered", String::new())
            }
        }
    }

    fn title_or_id(&self, window_id: &str) -> String {
        match self.title_of(window_id) {
            title if title.is_empty() && window_id == DESKTOP_ID => "the desktop".into(),
            title if title.is_empty() => window_id.into(),
            title => title,
        }
    }

    pub(crate) fn title_of(&self, window_id: &str) -> String {
        if let Some(build) = build_of(window_id) {
            return self.builds.get(build).map(|it| it.build.title.clone()).unwrap_or_default();
        }
        self.app(window_id).map(|app| app.title().to_string()).unwrap_or_default()
    }
}
