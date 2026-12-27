//! The page with what the person shares now: windows, workspaces or the whole desktop.
//!
//! The links are not here, because agents and guests can see this window too.

use os_core::{Command, IconName, Invite, Message, Role, Scope, SystemInfo, TextStyle, UiNode, tr};
use serde::Serialize;
use serde_json::json;

use super::Row;
use crate::apps::widgets::{button, column, dim, input, row, section, send_to, text};
use crate::desktop::DESKTOP_ID;

#[derive(Default, Serialize)]
pub struct Model {
    /// The link that the person types. It is a secret, so an agent doesn't see it in the model.
    #[serde(skip)]
    link: String,
}

impl Model {
    /// The rows for the list of pages.
    pub fn rows(&self, _system: &SystemInfo) -> Vec<Row> {
        vec![Row::new(IconName::Share, tr("Shared"))]
    }

    /// The page of the row `index`.
    pub fn view(&self, _index: usize, system: &SystemInfo) -> Vec<UiNode> {
        let mut page = vec![text(tr("Shared"), TextStyle::Heading)];
        if system.invites.is_empty() {
            page.push(dim(tr("Nothing is shared now.")));
        }
        page.extend(system.invites.iter().map(|invite| shared(invite, system)));
        let link = input("space_link", &self.link, tr("The link that somebody sent you"));
        let join = button("space_join", tr("Join"), !self.link.trim().is_empty());
        page.push(section(tr("Join somebody else"), vec![row(vec![link, join])]));
        page
    }

    pub fn update(&mut self, msg: &Message, _system: &SystemInfo) -> Vec<Command> {
        if let Some(link) = msg.text("value") {
            self.link = link.into();
        }
        if msg.msg_type == "space_join" || msg.payload["submit"] == true {
            let link = std::mem::take(&mut self.link);
            return vec![send_to(DESKTOP_ID, "os.join", json!({ "link": link.trim() }))];
        }
        Vec::new()
    }
}

fn shared(invite: &Invite, system: &SystemInfo) -> UiNode {
    let what = match &invite.scope {
        Scope::Desktop => tr("Whole desktop").to_string(),
        Scope::Space { id } | Scope::Window { id } => {
            let window = system.windows.iter().find(|window| window.id == *id);
            window.map_or(id, |window| &window.title).clone()
        }
    };
    let how = match invite.role {
        Role::Viewer => tr("Others can look at it."),
        Role::Editor | Role::Owner => tr("Others can use it."),
    };
    let stop = button(&format!("os.unshare:{}", invite.id), tr("Stop sharing"), true);
    column(vec![row(vec![text(what, Default::default()), stop]), dim(how)])
}
