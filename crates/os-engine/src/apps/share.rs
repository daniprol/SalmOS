//! The dialog behind `Share…` in the menu of a title: what others may do in the window, and the link for them.
//!
//! The link itself is not in it, because agents and guests can see this window too.

use std::fmt::Display;

use os_core::{
    App, AppState, ButtonKind, Capability, Command, Contact, IconName, Message, OsError, Role,
    Scope, SystemInfo, UiNode, tr, tr_with,
};
use serde::Serialize;
use serde_json::{Value, json};

use super::widgets::{button, dim, row, section, send_to, window};
use super::{SHARE_ID, patches_only};
use crate::lua::LuaHooks;

/// Always the same, because the window opens before the dialog knows what it is about.
const W: i32 = 460;
const H: i32 = 360;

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
    /// The key of the contact who gets the link. Without one, the person sends it in their own way.
    who: Option<String>,
    is_done: bool,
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
        self.hooks.messages(&["about", "may", "who", "send", "stop"], &self.view())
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
                model.is_done = false;
            }
            "who" => {
                let place = msg.index("index").and_then(|index| index.checked_sub(1));
                let contact = place.and_then(|place| contacts(&self.system).nth(place));
                model.who = contact.map(|it| it.card.key.clone());
                model.is_done = false;
            }
            "send" => {
                model.is_done = true;
                let role = if model.can_use { Role::Editor } else { Role::Viewer };
                let hand_out = match &model.who {
                    Some(key) => ("os.send_link", json!({ "role": role, "person": key })),
                    None => ("os.copy_link", json!({ "role": role })),
                };
                return vec![
                    send_to(&model.window, "os.share", json!({ "role": role })),
                    send_to(&model.window, hand_out.0, hand_out.1),
                ];
            }
            "stop" => {
                model.is_done = false;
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
        let Model { window: id, can_use, who, is_done } = &self.model;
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
        let name = who.as_ref().and_then(|key| self.system.circle.contact(key));
        let name = name.map(|it| &it.card.name as &dyn Display);
        let (label, picture) = match name {
            Some(name) => (tr_with("Invite {name}", &[("name", name)]), IconName::Person),
            None => (tr("Copy a link").into(), IconName::Link),
        };
        let mut send = UiNode::button("send", &label, ButtonKind::Primary);
        if let UiNode::Button { icon, .. } = &mut send {
            *icon = Some(picture);
        }
        let mut buttons = vec![send];
        let scope = match space {
            Some(_) => Scope::Space { id: id.clone() },
            None => Scope::window(id),
        };
        if self.system.invites.iter().any(|invite| invite.scope == scope) {
            buttons.push(button("stop", tr("Stop sharing"), true));
        }
        let how = if let (true, Some(name)) = (is_done, name) {
            &tr_with(
                "{name} finds the invitation in People. It works in the same network, until you stop sharing.",
                &[("name", name)],
            )
        } else if *is_done {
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
        let mut parts = vec![section(tr("They may"), vec![may]), dim(how), row(buttons)];
        if contacts(&self.system).next().is_some() {
            parts.insert(0, self.whom());
        }
        window(title, W, H, parts)
    }

    fn whom(&self) -> UiNode {
        let place = |key: &String| contacts(&self.system).position(|it| it.card.key == *key);
        let names = contacts(&self.system).map(|it| it.card.name.clone());
        let select = UiNode::Select {
            id: "who".into(),
            options: std::iter::once(tr("Whoever has the link").into()).chain(names).collect(),
            selected_index: self.model.who.as_ref().and_then(place).map_or(0, |place| place + 1),
        };
        section(tr("With whom"), vec![select])
    }
}

/// Everybody who can get a letter from the person.
fn contacts(system: &SystemInfo) -> impl Iterator<Item = &Contact> {
    system.circle.contacts.iter().filter(|it| it.agreed)
}
