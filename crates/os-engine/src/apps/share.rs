//! The dialog behind `Share…` in the menu of a title: what others may do in the window, and the link for them.
//!
//! The link itself is not in it, because agents and guests can see this window too.

use os_core::{
    App, AppState, ButtonKind, Capability, Command, IconName, Message, OsError, Role, Scope,
    SystemInfo, UiNode, tr, tr_with,
};
use serde::Serialize;
use serde_json::{Value, json};

use super::widgets::{button, dim, row, section, send_to, window};
use super::{SHARE_ID, patches_only};
use crate::lua::LuaHooks;

/// Always the same, because the window opens before the dialog knows what it is about.
const W: i32 = 460;
const H: i32 = 300;

#[derive(Default)]
pub struct Share {
    model: Model,
    system: SystemInfo,
    hooks: LuaHooks,
}

#[derive(Default, Serialize)]
struct Model {
    /// The window or workspace that it is about.
    window: String,
    /// Whether others may use it. Watching is the first choice.
    can_use: bool,
    is_copied: bool,
}

impl App for Share {
    fn id(&self) -> &str {
        SHARE_ID
    }

    fn title(&self) -> &str {
        tr("Share a window")
    }

    fn icon(&self) -> IconName {
        IconName::Share
    }

    fn state_json(&self) -> Value {
        json!(self.model)
    }

    fn available_messages(&self) -> Vec<String> {
        self.hooks.messages(&["about", "may", "copy", "stop"], &self.view())
    }

    fn update(&mut self, msg: Message) -> Vec<Command> {
        if let Some(commands) = self.hooks.update(&self.state_json(), &msg) {
            return commands;
        }
        let model = &mut self.model;
        match msg.msg_type.as_str() {
            "about" => {
                let window = msg.text("window").unwrap_or_default().into();
                *model = Model { window, ..Model::default() };
            }
            "may" => {
                model.can_use = msg.index("index") == Some(1);
                model.is_copied = false;
            }
            "copy" => {
                model.is_copied = true;
                let role = if model.can_use { Role::Editor } else { Role::Viewer };
                let role = json!({ "role": role });
                return vec![
                    send_to(&model.window, "os.share", role.clone()),
                    send_to(&model.window, "os.copy_link", role),
                ];
            }
            "stop" => {
                model.is_copied = false;
                return vec![send_to(&model.window, "os.unshare", json!({}))];
            }
            _ => {}
        }
        Vec::new()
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
        self.system = system.clone();
    }
}

impl Share {
    fn default_view(&self) -> UiNode {
        let Model { window: id, can_use, is_copied } = &self.model;
        let space = self.system.spaces.iter().find(|space| space.id == *id);
        let title = self.system.windows.iter().find(|window| window.id == *id);
        let title = space.map(|it| &it.name).or(title.map(|it| &it.title));
        let Some(title) = title else {
            let gone = dim(tr("The window is closed."));
            return window(self.title(), W, H, vec![gone]);
        };
        let may = UiNode::Radio {
            id: "may".into(),
            options: vec![tr("Watch").into(), tr("Use it with me").into()],
            selected_index: usize::from(*can_use),
        };
        let mut copy = UiNode::button("copy", tr("Copy a link"), ButtonKind::Primary);
        if let UiNode::Button { icon, .. } = &mut copy {
            *icon = Some(IconName::Link);
        }
        let mut buttons = vec![copy];
        let scope = match space {
            Some(_) => Scope::Space { id: id.clone() },
            None => Scope::window(id),
        };
        if self.system.invites.iter().any(|invite| invite.scope == scope) {
            buttons.push(button("stop", tr("Stop sharing"), true));
        }
        let how = if *is_copied {
            tr(
                "The link is copied. Send it to whoever you want here: they open it in People, with Join. It works in the same network, until you stop sharing.",
            )
        } else if space.is_some() {
            tr(
                "They see all windows of this workspace, and its files through them. They see nothing else of your computer.",
            )
        } else if *can_use {
            tr(
                "They see this window and nothing else of your desktop. What they change is saved, and Undo takes it back.",
            )
        } else {
            tr("They see this window and nothing else of your desktop.")
        };
        let title = tr_with("Share {name}", &[("name", title)]);
        window(title, W, H, vec![section(tr("They may"), vec![may]), dim(how), row(buttons)])
    }
}
