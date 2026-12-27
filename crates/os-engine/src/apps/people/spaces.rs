//! The page with what the person shares now: windows, workspaces or the whole desktop.
//!
//! The links are not here, because agents and guests can see this window too.

use os_core::{Command, IconName, Invite, Message, Role, Scope, SystemInfo, TextStyle, UiNode, tr};
use serde::Serialize;

use super::Row;
use crate::apps::widgets::{button, column, dim, row, text};

#[derive(Default, Serialize)]
pub struct Model {}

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
        page
    }

    pub fn update(&mut self, _msg: &Message, _system: &SystemInfo) -> Vec<Command> {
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
